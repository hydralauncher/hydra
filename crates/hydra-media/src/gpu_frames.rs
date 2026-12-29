//! Windows: hardware-decoded video frames that stay on the GPU.
//!
//! D3D11VA decodes into a texture array that only FFmpeg's device can read.
//! Each decoded frame is copied GPU to GPU into an NV12 texture shared with
//! an NT handle and a keyed mutex; the UI's renderer opens that handle on its
//! own device and converts YCbCr to RGB in its shader (gpui-ce's
//! `SurfaceSource::WindowsVideo`). Nothing passes through system memory:
//! no `av_hwframe_transfer_data`, no `sws_scale`, no atlas upload. This is
//! how Chromium and Discord's desktop client show video.
//!
//! Frames decoded in software (no D3D11VA: AV1 or VP9 the GPU can't do,
//! `HYDRA_VIDEO_SOFTWARE`) take the same way through `Uploader`: their 8-bit
//! 4:2:0 planes are written as NV12 into a staging texture and copied into
//! the pool, instead of a BGRA conversion and a new atlas image per frame.
//!
//! The textures come from a small pool. A slot is reused only once nothing
//! holds its picture anymore (the frame queue, the frame on screen, a scene
//! the renderer still draws).

use ffmpeg_next as ff;
use std::any::Any;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use windows::Win32::Foundation::{CloseHandle, HANDLE, S_OK};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX,
    D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    DXGI_SHARED_RESOURCE_READ, DXGI_SHARED_RESOURCE_WRITE, IDXGIKeyedMutex, IDXGIResource1,
};
use windows::core::{Interface, PCWSTR};

/// Slots a pool starts with: the decoded queue (`MAX_FRAMES`), the frame on
/// screen and the one being replaced, with room to spare.
const POOL_SLOTS: usize = 8;
/// A pool grows past `POOL_SLOTS` only while every slot is held, up to this
/// (a high frame rate video queues up to `video::MAX_FAST_FRAMES`).
const MAX_POOL_SLOTS: usize = 24;
/// How long a copy waits for the renderer to finish drawing a slot.
const MUTEX_WAIT_MS: u32 = 100;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// How a frame's YCbCr values map to RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    Bt709Limited,
    Bt601Limited,
    Bt601Full,
}

/// A decoded frame in a shared NV12 texture.
#[derive(Clone)]
pub struct GpuPicture {
    texture: Arc<SharedTexture>,
    pub width: u32,
    pub height: u32,
    pub color: ColorSpace,
}

impl GpuPicture {
    /// The texture's NT handle (open it with `OpenSharedResource1`).
    pub fn handle(&self) -> isize {
        self.texture.handle.0 as isize
    }

    /// Unique for the texture's lifetime: a renderer's cache key.
    pub fn id(&self) -> u64 {
        self.texture.id
    }

    /// Keeps the texture and its handle open while held.
    pub fn keepalive(&self) -> Arc<dyn Any + Send + Sync> {
        self.texture.clone()
    }
}

struct SharedTexture {
    texture: ManuallyDrop<ID3D11Texture2D>,
    mutex: ManuallyDrop<IDXGIKeyedMutex>,
    handle: HANDLE,
    id: u64,
}

struct Retired {
    _texture: ID3D11Texture2D,
    _mutex: IDXGIKeyedMutex,
}

unsafe impl Send for Retired {}

fn retire(retired: Retired) {
    static RELEASES: OnceLock<Option<mpsc::Sender<Retired>>> = OnceLock::new();
    let releases = RELEASES.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("video-release".into())
            .spawn(move || rx.into_iter().for_each(drop::<Retired>))
            .ok()?;
        Some(tx)
    });
    if let Some(releases) = releases {
        let _ = releases.send(retired);
    }
}

// SAFETY: D3D11 resources are free-threaded (only device contexts are not),
// and the handle is a plain kernel handle.
unsafe impl Send for SharedTexture {}
unsafe impl Sync for SharedTexture {}

impl Drop for SharedTexture {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
            retire(Retired {
                _texture: ManuallyDrop::take(&mut self.texture),
                _mutex: ManuallyDrop::take(&mut self.mutex),
            });
        }
    }
}

/// The shared textures of one decoder (device) and frame size.
pub(crate) struct Pool {
    device: ID3D11Device,
    width: u32,
    height: u32,
    slots: Vec<Arc<SharedTexture>>,
    next: usize,
}

/// The frame's D3D11VA device context, when it is a D3D11 frame of NV12.
///
/// # Safety
/// `frame` is a decoded frame.
unsafe fn d3d11_device(frame: &ff::frame::Video) -> Option<*mut ff::ffi::AVD3D11VADeviceContext> {
    unsafe {
        let raw = frame.as_ptr();
        if (*raw).format != ff::ffi::AVPixelFormat::AV_PIX_FMT_D3D11 as i32
            || (*raw).hw_frames_ctx.is_null()
        {
            return None;
        }
        let frames = (*(*raw).hw_frames_ctx).data as *const ff::ffi::AVHWFramesContext;
        if (*frames).sw_format != ff::ffi::AVPixelFormat::AV_PIX_FMT_NV12 {
            return None; // P010 (10-bit) and others: the CPU path
        }
        let device = (*frames).device_ctx;
        if device.is_null() {
            return None;
        }
        Some((*device).hwctx as *mut ff::ffi::AVD3D11VADeviceContext)
    }
}

/// The color space FFmpeg reports for `frame` (BT.709 unless it says SD).
/// `None` for full-range video that isn't BT.601 (the renderer's shader has
/// no full-range BT.709): the caller converts it on the CPU.
pub(crate) fn color_space(frame: &ff::frame::Video) -> Option<ColorSpace> {
    use ff::format::Pixel;
    use ff::util::color::{Range, Space};
    // the JPEG pixel formats are full range whatever the range field says
    let full = frame.color_range() == Range::JPEG || frame.format() == Pixel::YUVJ420P;
    let sd = matches!(
        frame.color_space(),
        Space::BT470BG | Space::SMPTE170M | Space::FCC
    );
    Some(match frame.color_space() {
        // full range: BT.601, the JPEG convention, when nothing says otherwise
        _ if full && (sd || frame.color_space() == Space::Unspecified) => ColorSpace::Bt601Full,
        _ if full => return None,
        _ if sd => ColorSpace::Bt601Limited,
        // Unspecified: video at HD sizes is BT.709 (what browsers assume).
        Space::Unspecified if frame.height() < 720 => ColorSpace::Bt601Limited,
        _ => ColorSpace::Bt709Limited,
    })
}

impl Pool {
    fn new(device: ID3D11Device, width: u32, height: u32) -> Self {
        Self {
            device,
            width,
            height,
            slots: Vec::new(),
            next: 0,
        }
    }

    fn create_slot(&self) -> windows::core::Result<Arc<SharedTexture>> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: self.width,
            Height: self.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0
                | D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX.0) as u32,
        };
        let mut texture = None;
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut texture))?
        };
        let texture = texture
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        let resource: IDXGIResource1 = texture.cast()?;
        let handle = unsafe {
            resource.CreateSharedHandle(
                None,
                (DXGI_SHARED_RESOURCE_READ | DXGI_SHARED_RESOURCE_WRITE).0,
                PCWSTR::null(),
            )?
        };
        let mutex: IDXGIKeyedMutex = texture.cast()?;
        Ok(Arc::new(SharedTexture {
            texture: ManuallyDrop::new(texture),
            mutex: ManuallyDrop::new(mutex),
            handle,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        }))
    }

    /// A slot nothing else holds, growing the pool when all are in use.
    fn free_slot(&mut self) -> Option<Arc<SharedTexture>> {
        if self.slots.len() < POOL_SLOTS {
            let slot = self.create_slot().ok()?;
            self.slots.push(slot.clone());
            return Some(slot);
        }
        for step in 0..self.slots.len() {
            let i = (self.next + step) % self.slots.len();
            if Arc::strong_count(&self.slots[i]) == 1 {
                self.next = i + 1;
                return Some(self.slots[i].clone());
            }
        }
        if self.slots.len() < MAX_POOL_SLOTS {
            let slot = self.create_slot().ok()?;
            self.slots.push(slot.clone());
            return Some(slot);
        }
        None
    }
}

/// Copies a D3D11VA frame of NV12 into a shared texture. `None` when the
/// frame is not one (software decode, 10-bit) or the copy can't be made:
/// the caller converts it on the CPU instead.
pub(crate) fn share(pool: &mut Option<Pool>, frame: &ff::frame::Video) -> Option<GpuPicture> {
    unsafe {
        let hwctx = d3d11_device(frame)?;
        let color = color_space(frame)?;
        let device_raw = (*hwctx).device as *mut std::ffi::c_void;
        let context_raw = (*hwctx).device_context as *mut std::ffi::c_void;
        let device = ID3D11Device::from_raw_borrowed(&device_raw)?;
        let context = ID3D11DeviceContext::from_raw_borrowed(&context_raw)?;
        let raw = frame.as_ptr();
        let source_raw = (*raw).data[0] as *mut std::ffi::c_void;
        let source = ID3D11Texture2D::from_raw_borrowed(&source_raw)?;
        let index = (*raw).data[1] as usize as u32;
        // NV12 planes are subsampled 2x2: even sides.
        let width = frame.width() & !1;
        let height = frame.height() & !1;
        if width == 0 || height == 0 {
            return None;
        }
        if pool.as_ref().is_none_or(|p| {
            p.device.as_raw() != device.as_raw() || (p.width, p.height) != (width, height)
        }) {
            *pool = Some(Pool::new(device.clone(), width, height));
        }
        let slot = pool.as_mut()?.free_slot()?;

        let acquired = (Interface::vtable(&*slot.mutex).AcquireSync)(
            Interface::as_raw(&*slot.mutex),
            0,
            MUTEX_WAIT_MS,
        );
        if acquired != S_OK {
            return None;
        }
        // FFmpeg's lock guards its device context against the decoder.
        if let Some(lock) = (*hwctx).lock {
            lock((*hwctx).lock_ctx);
        }
        let region = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: width,
            bottom: height,
            back: 1,
        };
        context.CopySubresourceRegion(
            &*slot.texture,
            0,
            0,
            0,
            0,
            source,
            index,
            Some(&region as *const _),
        );
        context.Flush();
        if let Some(unlock) = (*hwctx).unlock {
            unlock((*hwctx).lock_ctx);
        }
        let _ = slot.mutex.ReleaseSync(0);

        Some(GpuPicture {
            texture: slot,
            width,
            height,
            color,
        })
    }
}

/// A device of our own for frames decoded in software (no D3D11VA device to
/// borrow), with an NV12 staging texture the CPU writes and the GPU copies
/// into the pool's shared textures.
pub(crate) struct Uploader {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Option<Pool>,
    staging: Option<(u32, u32, ID3D11Texture2D)>,
}

impl Uploader {
    pub(crate) fn new() -> Option<Self> {
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
        use windows::Win32::Graphics::Direct3D11::{
            D3D11_CREATE_DEVICE_FLAG, D3D11_SDK_VERSION, D3D11CreateDevice,
        };
        let mut device = None;
        let mut context = None;
        // The default adapter, the one FFmpeg's D3D11VA device and a renderer
        // on the GPU pick first too (shared textures stay on one GPU). A
        // software renderer doesn't: `video::use_cpu_frames`.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .ok()?;
        }
        Some(Uploader {
            device: device?,
            context: context?,
            pool: None,
            staging: None,
        })
    }

    /// Uploads a software-decoded 8-bit 4:2:0 frame (YUV420P, YUVJ420P or
    /// NV12) as NV12 into a shared texture. `None` for other formats, or
    /// when the upload can't be made: the caller converts it on the CPU.
    pub(crate) fn upload(&mut self, frame: &ff::frame::Video) -> Option<GpuPicture> {
        use ff::format::Pixel;
        use windows::Win32::Graphics::Direct3D11::{
            D3D11_CPU_ACCESS_WRITE, D3D11_MAP_WRITE, D3D11_MAPPED_SUBRESOURCE, D3D11_USAGE_STAGING,
        };
        let color = color_space(frame)?;
        let planar = match frame.format() {
            Pixel::YUV420P | Pixel::YUVJ420P => true,
            Pixel::NV12 => false,
            _ => return None,
        };
        let width = frame.width() & !1;
        let height = frame.height() & !1;
        if width == 0 || height == 0 {
            return None;
        }
        if self
            .pool
            .as_ref()
            .is_none_or(|p| (p.width, p.height) != (width, height))
        {
            self.pool = Some(Pool::new(self.device.clone(), width, height));
        }
        if self
            .staging
            .as_ref()
            .is_none_or(|(w, h, _)| (*w, *h) != (width, height))
        {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
            };
            let mut texture = None;
            unsafe {
                self.device
                    .CreateTexture2D(&desc, None, Some(&mut texture))
                    .ok()?
            };
            self.staging = Some((width, height, texture?));
        }
        let staging = self.staging.as_ref()?.2.clone();
        let slot = self.pool.as_mut()?.free_slot()?;

        // Write the staging texture: the Y rows, then the CbCr rows (NV12
        // keeps the chroma plane right after the luma plane, same pitch).
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_WRITE, 0, Some(&mut mapped))
                .ok()?;
            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData as *mut u8;
            let (w, h) = (width as usize, height as usize);
            let luma = frame.data(0);
            let luma_stride = frame.stride(0);
            for y in 0..h {
                std::ptr::copy_nonoverlapping(
                    luma.as_ptr().add(y * luma_stride),
                    base.add(y * pitch),
                    w,
                );
            }
            let chroma_base = base.add(h * pitch);
            if planar {
                let (cb, cr) = (frame.data(1), frame.data(2));
                let (cb_stride, cr_stride) = (frame.stride(1), frame.stride(2));
                for y in 0..h / 2 {
                    let row = std::slice::from_raw_parts_mut(chroma_base.add(y * pitch), w);
                    let cb_row = &cb[y * cb_stride..y * cb_stride + w / 2];
                    let cr_row = &cr[y * cr_stride..y * cr_stride + w / 2];
                    for (x, pair) in row.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                        pair[0] = cb_row[x];
                        pair[1] = cr_row[x];
                    }
                }
            } else {
                let chroma = frame.data(1);
                let chroma_stride = frame.stride(1);
                for y in 0..h / 2 {
                    std::ptr::copy_nonoverlapping(
                        chroma.as_ptr().add(y * chroma_stride),
                        chroma_base.add(y * pitch),
                        w,
                    );
                }
            }
            self.context.Unmap(&staging, 0);

            let acquired = (Interface::vtable(&*slot.mutex).AcquireSync)(
                Interface::as_raw(&*slot.mutex),
                0,
                MUTEX_WAIT_MS,
            );
            if acquired != S_OK {
                return None;
            }
            self.context.CopyResource(&*slot.texture, &staging);
            self.context.Flush();
            let _ = slot.mutex.ReleaseSync(0);
        }

        Some(GpuPicture {
            texture: slot,
            width,
            height,
            color,
        })
    }
}

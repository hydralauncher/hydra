use std::ffi::c_void;

use windows::Win32::Graphics::Direct3D9::*;
use windows::core::Result;

use hydra_overlay_client::frame::StagedFrame;

const TARGET_LIMIT: u32 = 4;
const VERTEX_FORMAT: u32 = D3DFVF_XYZRHW | D3DFVF_TEX1;
const COLOR_WRITE_ALL: u32 = 0xF;

#[repr(C)]
struct Vertex {
    position: [f32; 4],
    uv: [f32; 2],
}

pub(super) struct Renderer {
    texture: IDirect3DTexture9,
    width: u32,
    height: u32,
    uploaded_seq: u32,
}

unsafe impl Send for Renderer {}

struct Targets {
    colors: Vec<(u32, Option<IDirect3DSurface9>)>,
    depth: Option<IDirect3DSurface9>,
    stream_frequency: Option<u32>,
}

impl Targets {
    unsafe fn capture(device: &IDirect3DDevice9) -> Self {
        let mut capabilities = D3DCAPS9::default();
        let count = unsafe { device.GetDeviceCaps(&mut capabilities) }
            .map_or(1, |()| capabilities.NumSimultaneousRTs)
            .clamp(1, TARGET_LIMIT);
        let mut frequency = 0;
        Self {
            colors: (0..count)
                .map(|index| (index, unsafe { device.GetRenderTarget(index) }.ok()))
                .collect(),
            depth: unsafe { device.GetDepthStencilSurface() }.ok(),
            stream_frequency: unsafe { device.GetStreamSourceFreq(0, &mut frequency) }
                .is_ok()
                .then_some(frequency)
                .filter(|frequency| *frequency != 0),
        }
    }

    unsafe fn restore(&self, device: &IDirect3DDevice9) {
        unsafe {
            for (index, surface) in &self.colors {
                if surface.is_some() || *index > 0 {
                    let _ = device.SetRenderTarget(*index, surface.as_ref());
                }
            }
            let _ = device.SetDepthStencilSurface(self.depth.as_ref());
            if let Some(frequency) = self.stream_frequency {
                let _ = device.SetStreamSourceFreq(0, frequency);
            }
        }
    }
}

pub(super) fn size_of_surface(surface: &IDirect3DSurface9) -> Option<(u32, u32)> {
    let mut description = D3DSURFACE_DESC::default();
    unsafe { surface.GetDesc(&mut description) }.ok()?;
    (description.Width > 0 && description.Height > 0)
        .then_some((description.Width, description.Height))
}

impl Renderer {
    pub(super) fn new(device: &IDirect3DDevice9, frame: &StagedFrame) -> Result<Self> {
        let mut texture = None;
        unsafe {
            device.CreateTexture(
                frame.width,
                frame.height,
                1,
                D3DUSAGE_DYNAMIC as u32,
                D3DFMT_A8R8G8B8,
                D3DPOOL_DEFAULT,
                &mut texture,
                std::ptr::null_mut(),
            )
        }?;
        Ok(Self {
            texture: texture.ok_or_else(windows::core::Error::empty)?,
            width: frame.width,
            height: frame.height,
            uploaded_seq: 0,
        })
    }

    pub(super) fn fits(&self, frame: &StagedFrame) -> bool {
        self.width == frame.width && self.height == frame.height
    }

    fn upload(&mut self, frame: &StagedFrame) -> Result<()> {
        if self.uploaded_seq == frame.seq {
            return Ok(());
        }
        let mut locked = D3DLOCKED_RECT::default();
        unsafe {
            self.texture
                .LockRect(0, &mut locked, std::ptr::null(), D3DLOCK_DISCARD as u32)
        }?;
        let row = self.width as usize * 4;
        for (index, source) in frame.pixels.chunks_exact(row).enumerate() {
            let destination = unsafe {
                std::slice::from_raw_parts_mut(
                    locked
                        .pBits
                        .cast::<u8>()
                        .offset(index as isize * locked.Pitch as isize),
                    row,
                )
            };
            for (to, from) in destination
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(source.as_chunks::<4>().0)
            {
                *to = [from[2], from[1], from[0], from[3]];
            }
        }
        unsafe { self.texture.UnlockRect(0) }?;
        self.uploaded_seq = frame.seq;
        Ok(())
    }

    pub(super) fn draw(
        &mut self,
        device: &IDirect3DDevice9,
        target: &IDirect3DSurface9,
        frame: &StagedFrame,
        (width, height): (u32, u32),
    ) -> Result<()> {
        self.upload(frame)?;
        let rect = frame
            .placement
            .target(frame.width, frame.height, width, height);
        let (left, top) = (rect.x - 0.5, rect.y - 0.5);
        let (right, bottom) = (left + rect.width, top + rect.height);
        let corner = |x: f32, y: f32, u: f32, v: f32| Vertex {
            position: [x, y, 0.0, 1.0],
            uv: [u, v],
        };
        let corners = [
            corner(left, top, 0.0, 0.0),
            corner(right, top, 1.0, 0.0),
            corner(left, bottom, 0.0, 1.0),
            corner(right, bottom, 1.0, 1.0),
        ];
        unsafe {
            let state = device.CreateStateBlock(D3DSBT_ALL)?;
            let targets = Targets::capture(device);
            let scene = device.BeginScene().is_ok();
            let drawn = self.paint(device, target, targets.colors.len() as u32, &corners);
            targets.restore(device);
            let _ = state.Apply();
            if scene {
                let _ = device.EndScene();
            }
            drawn
        }
    }

    unsafe fn paint(
        &self,
        device: &IDirect3DDevice9,
        target: &IDirect3DSurface9,
        target_count: u32,
        corners: &[Vertex; 4],
    ) -> Result<()> {
        unsafe {
            device.SetRenderTarget(0, target)?;
            for index in 1..target_count {
                let _ = device.SetRenderTarget(index, None::<&IDirect3DSurface9>);
            }
            let _ = device.SetDepthStencilSurface(None::<&IDirect3DSurface9>);
            let _ = device.SetStreamSourceFreq(0, 1);
            device.SetVertexShader(None::<&IDirect3DVertexShader9>)?;
            device.SetPixelShader(None::<&IDirect3DPixelShader9>)?;
            device.SetFVF(VERTEX_FORMAT)?;
            device.SetTexture(0, &self.texture)?;
            for (state, value) in [
                (D3DRS_ZENABLE, 0),
                (D3DRS_ZWRITEENABLE, 0),
                (D3DRS_STENCILENABLE, 0),
                (D3DRS_FILLMODE, D3DFILL_SOLID.0 as u32),
                (D3DRS_CULLMODE, D3DCULL_NONE.0 as u32),
                (D3DRS_LIGHTING, 0),
                (D3DRS_FOGENABLE, 0),
                (D3DRS_SPECULARENABLE, 0),
                (D3DRS_CLIPPING, 1),
                (D3DRS_CLIPPLANEENABLE, 0),
                (D3DRS_VERTEXBLEND, 0),
                (D3DRS_WRAP0, 0),
                (D3DRS_SCISSORTESTENABLE, 0),
                (D3DRS_SRGBWRITEENABLE, 0),
                (D3DRS_ALPHATESTENABLE, 0),
                (D3DRS_COLORWRITEENABLE, COLOR_WRITE_ALL),
                (D3DRS_MULTISAMPLEMASK, u32::MAX),
                (D3DRS_ALPHABLENDENABLE, 1),
                (D3DRS_BLENDOP, D3DBLENDOP_ADD.0 as u32),
                (D3DRS_SRCBLEND, D3DBLEND_SRCALPHA.0 as u32),
                (D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA.0 as u32),
                (D3DRS_SEPARATEALPHABLENDENABLE, 1),
                (D3DRS_BLENDOPALPHA, D3DBLENDOP_ADD.0 as u32),
                (D3DRS_SRCBLENDALPHA, D3DBLEND_ONE.0 as u32),
                (D3DRS_DESTBLENDALPHA, D3DBLEND_INVSRCALPHA.0 as u32),
            ] {
                let _ = device.SetRenderState(state, value);
            }
            for (state, value) in [
                (D3DTSS_COLOROP, D3DTOP_SELECTARG1.0 as u32),
                (D3DTSS_COLORARG1, D3DTA_TEXTURE),
                (D3DTSS_ALPHAOP, D3DTOP_SELECTARG1.0 as u32),
                (D3DTSS_ALPHAARG1, D3DTA_TEXTURE),
                (D3DTSS_TEXCOORDINDEX, 0),
                (D3DTSS_TEXTURETRANSFORMFLAGS, 0),
                (D3DTSS_RESULTARG, D3DTA_CURRENT),
            ] {
                let _ = device.SetTextureStageState(0, state, value);
            }
            let _ = device.SetTextureStageState(1, D3DTSS_COLOROP, D3DTOP_DISABLE.0 as u32);
            let _ = device.SetTextureStageState(1, D3DTSS_ALPHAOP, D3DTOP_DISABLE.0 as u32);
            for (state, value) in [
                (D3DSAMP_ADDRESSU, D3DTADDRESS_CLAMP.0 as u32),
                (D3DSAMP_ADDRESSV, D3DTADDRESS_CLAMP.0 as u32),
                (D3DSAMP_MINFILTER, D3DTEXF_LINEAR.0 as u32),
                (D3DSAMP_MAGFILTER, D3DTEXF_LINEAR.0 as u32),
                (D3DSAMP_MIPFILTER, D3DTEXF_NONE.0 as u32),
                (D3DSAMP_SRGBTEXTURE, 0),
            ] {
                let _ = device.SetSamplerState(0, state, value);
            }
            device.DrawPrimitiveUP(
                D3DPT_TRIANGLESTRIP,
                2,
                corners.as_ptr().cast::<c_void>(),
                size_of::<Vertex>() as u32,
            )
        }
    }
}

use anyhow::Result;

pub struct Readback<'a> {
    pub width: u32,
    pub height: u32,
    pub row_pitch: usize,
    pub bgra_order: bool,
    pub pixels: &'a [u8],
}

#[cfg(windows)]
mod windows_renderer {
    use std::cell::RefCell;

    use anyhow::Context;
    use gpui::OffscreenRenderer;
    use gpui_windows::DirectXOffscreenRenderer;
    use windows::Win32::Graphics::{
        Direct3D11::{
            D3D11_CPU_ACCESS_READ, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ,
            D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Device,
            ID3D11DeviceContext, ID3D11Texture2D,
        },
        Dxgi::DXGI_ERROR_WAS_STILL_DRAWING,
    };
    use windows::core::Interface;

    use super::{Readback, Result};

    struct Staging {
        texture: ID3D11Texture2D,
        width: u32,
        height: u32,
    }

    pub struct Offscreen {
        inner: DirectXOffscreenRenderer,
        staging: RefCell<Option<Staging>>,
    }

    impl Offscreen {
        pub fn new(adapter: Option<u64>) -> Result<Self> {
            Ok(Self {
                inner: DirectXOffscreenRenderer::new(adapter)?,
                staging: RefCell::new(None),
            })
        }

        pub fn boxed(&self) -> Box<dyn OffscreenRenderer> {
            Box::new(self.inner.clone())
        }

        pub fn queue_readback(&self) -> Result<()> {
            let target = self
                .inner
                .target_raw()
                .context("offscreen target unavailable")?;
            let (device, context) = self
                .inner
                .device_raw()
                .context("offscreen device unavailable")?;
            let target =
                unsafe { ID3D11Texture2D::from_raw_borrowed(&target) }.context("missing target")?;
            let device =
                unsafe { ID3D11Device::from_raw_borrowed(&device) }.context("missing device")?;
            let context = unsafe { ID3D11DeviceContext::from_raw_borrowed(&context) }
                .context("missing device context")?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe { target.GetDesc(&mut desc) };
            let mut staging = self.staging.borrow_mut();
            if !staging
                .as_ref()
                .is_some_and(|image| image.width == desc.Width && image.height == desc.Height)
            {
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                desc.MiscFlags = 0;
                let mut texture = None;
                unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture))? };
                *staging = Some(Staging {
                    texture: texture.context("no staging texture created")?,
                    width: desc.Width,
                    height: desc.Height,
                });
            }
            let staging = staging.as_ref().context("missing staging texture")?;
            unsafe {
                context.CopyResource(&staging.texture, target);
                context.Flush();
            }
            Ok(())
        }

        pub fn read_pending(&self, read: impl FnOnce(Readback<'_>)) -> Result<bool> {
            let staging = self.staging.borrow();
            let Some(staging) = staging.as_ref() else {
                return Ok(false);
            };
            let (_, context) = self
                .inner
                .device_raw()
                .context("offscreen device unavailable")?;
            let context = unsafe { ID3D11DeviceContext::from_raw_borrowed(&context) }
                .context("missing device context")?;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            let result = unsafe {
                context.Map(
                    &staging.texture,
                    0,
                    D3D11_MAP_READ,
                    D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                    Some(&mut mapped),
                )
            };
            match result {
                Err(error) if error.code() == DXGI_ERROR_WAS_STILL_DRAWING => return Ok(false),
                result => result?,
            }
            let row_pitch = mapped.RowPitch as usize;
            let pixels = unsafe {
                std::slice::from_raw_parts(
                    mapped.pData.cast::<u8>(),
                    row_pitch * staging.height as usize,
                )
            };
            let result = super::super::guarded(|| {
                read(Readback {
                    width: staging.width,
                    height: staging.height,
                    row_pitch,
                    bgra_order: true,
                    pixels,
                })
            });
            unsafe { context.Unmap(&staging.texture, 0) };
            result.map(|()| true)
        }
    }
}

#[cfg(windows)]
pub use windows_renderer::Offscreen;

#[cfg(target_os = "linux")]
mod linux {
    use std::{cell::RefCell, rc::Rc, sync::Arc};

    use gpui::{DevicePixels, OffscreenRenderer, PlatformAtlas, Scene, Size};
    use gpui_wgpu::WgpuHeadlessRenderer;

    use super::{Readback, Result};

    #[derive(Clone)]
    pub struct Offscreen(Rc<RefCell<WgpuHeadlessRenderer>>);

    impl Offscreen {
        pub fn new(_: Option<u64>) -> Result<Self> {
            Ok(Self(Rc::new(RefCell::new(
                WgpuHeadlessRenderer::new_transparent()?,
            ))))
        }

        pub fn boxed(&self) -> Box<dyn OffscreenRenderer> {
            Box::new(self.clone())
        }

        pub fn queue_readback(&self) -> Result<()> {
            Ok(())
        }

        pub fn read_pending(&self, read: impl FnOnce(Readback<'_>)) -> Result<bool> {
            let Some(image) = self.0.borrow_mut().read_pending()? else {
                return Ok(false);
            };
            read(Readback {
                width: image.width(),
                height: image.height(),
                row_pitch: image.width() as usize * 4,
                bgra_order: false,
                pixels: image.as_raw(),
            });
            Ok(true)
        }
    }

    impl OffscreenRenderer for Offscreen {
        fn draw(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<()> {
            self.0.borrow_mut().draw(scene, size)
        }

        fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
            self.0.borrow().sprite_atlas()
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::Offscreen;

#[cfg(not(any(windows, target_os = "linux")))]
pub struct Offscreen;

#[cfg(not(any(windows, target_os = "linux")))]
impl Offscreen {
    pub fn new(_: Option<u64>) -> Result<Self> {
        anyhow::bail!("no offscreen renderer for this platform")
    }

    pub fn boxed(&self) -> Box<dyn gpui::OffscreenRenderer> {
        unreachable!()
    }

    pub fn queue_readback(&self) -> Result<()> {
        Ok(())
    }

    pub fn read_pending(&self, _: impl FnOnce(Readback<'_>)) -> Result<bool> {
        Ok(false)
    }
}

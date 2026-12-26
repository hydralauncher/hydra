use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyWindowHandle, App, AppContext, ImageId, RenderImage, WeakEntity, Window};
use hydra_media::clip::Clip;
use hydra_media::video::Picture;
use image::RgbaImage;

use crate::game::media::VideoFrame;
use crate::services::covered;
use crate::ui_thread;

#[derive(Default)]
pub struct SharedFrame {
    tile: Option<ImageId>,
    image: Option<Arc<RenderImage>>,
}

impl SharedFrame {
    pub fn set(&mut self, bgra: RgbaImage) -> Option<RgbaImage> {
        let (width, height) = bgra.dimensions();
        let fits = self.image.as_ref().is_some_and(|image| {
            let size = image.size(0);
            (size.width.0, size.height.0) == (width as i32, height as i32)
        });
        if !fits {
            self.clear();
        }
        let tile = *self.tile.get_or_insert_with(RenderImage::new_shared_tile);
        let image = RenderImage::new(vec![image::Frame::new(bgra)]).sharing_tile(tile);
        let previous = self.image.replace(Arc::new(image))?;
        Some(previous.into_frames()?.pop()?.into_buffer())
    }

    pub fn image(&self) -> Option<Arc<RenderImage>> {
        self.image.clone()
    }

    pub fn show(&self, window: &mut Window) -> bool {
        self.image
            .as_ref()
            .is_some_and(|image| window.show_shared_frame(image))
    }

    pub fn clear(&mut self) {
        self.image = None;
        if let Some(tile) = self.tile.take() {
            gpui::release_shared_tile(tile);
        }
    }
}

impl Drop for SharedFrame {
    fn drop(&mut self) {
        self.clear();
    }
}

pub struct ClipPlayback {
    clip: Clip,
    on_screen: Cell<bool>,
}

impl ClipPlayback {
    pub fn set_on_screen(&self, on_screen: bool, window: &Window) {
        let on_screen = on_screen && !covered::is_covered(window);
        self.on_screen.set(on_screen);
        if on_screen {
            self.clip.seen();
        }
    }
}

pub struct ClipView {
    playback: Rc<ClipPlayback>,
    frame: SharedFrame,
    #[cfg(windows)]
    slot: gpui::WindowsVideoSlot,
}

impl ClipView {
    pub fn start<T: 'static>(
        bytes: Vec<u8>,
        max_width: u32,
        window: fn(&App) -> Option<AnyWindowHandle>,
        view: WeakEntity<T>,
        wake: impl Fn(&mut T, &mut Window) -> bool + Clone + Send + 'static,
    ) -> ClipView {
        Self::start_on(false, bytes, max_width, window, view, wake)
    }

    pub fn start_on<T: 'static>(
        gpu: bool,
        bytes: Vec<u8>,
        max_width: u32,
        window: fn(&App) -> Option<AnyWindowHandle>,
        view: WeakEntity<T>,
        wake: impl Fn(&mut T, &mut Window) -> bool + Clone + Send + 'static,
    ) -> ClipView {
        let clip = Clip::start(bytes, max_width, gpu, move || {
            let (view, wake) = (view.clone(), wake.clone());
            ui_thread::invoke(move |cx| show_or_draw(window(cx), &view, wake, cx));
        });
        ClipView {
            playback: Rc::new(ClipPlayback {
                clip,
                on_screen: Cell::new(false),
            }),
            frame: SharedFrame::default(),
            #[cfg(windows)]
            slot: gpui::WindowsVideoSlot::new(),
        }
    }

    pub fn playback(&self) -> Rc<ClipPlayback> {
        self.playback.clone()
    }

    pub fn image(&self) -> Option<Arc<RenderImage>> {
        self.frame.image()
    }

    pub fn video(&self) -> Option<VideoFrame> {
        #[cfg(windows)]
        if self.slot.current().is_some() {
            return Some(VideoFrame::Surface(self.slot.clone()));
        }
        self.image().map(VideoFrame::Image)
    }

    #[cfg(windows)]
    fn show_texture(&self, picture: Option<Picture>, window: &Window) -> bool {
        let is_painted = self.slot.current().is_some();
        if let Some(picture) = picture {
            VideoFrame::new(picture, &self.slot);
        }
        if is_painted && self.playback.on_screen.get() && !covered::is_covered(window) {
            self.playback.clip.seen();
            window.request_present();
        }
        is_painted
    }

    pub fn wake(&mut self, window: &mut Window) -> bool {
        let picture = self.playback.clip.take_frame();
        #[cfg(windows)]
        if matches!(picture, Some(Picture::Gpu(_)))
            || (picture.is_none() && self.slot.current().is_some())
        {
            return self.show_texture(picture, window);
        }
        if let Some(Picture::Pixels(frame)) = picture {
            #[cfg(windows)]
            self.slot.clear();
            if let Some(previous) = self.frame.set(frame) {
                self.playback.clip.reuse(previous);
            }
        }
        if crate::theme::software_rendering() || !self.frame.show(window) {
            return false;
        }
        if self.playback.on_screen.get() && !covered::is_covered(window) {
            self.playback.clip.seen();
        }
        true
    }
}

pub fn show_or_draw<T: 'static>(
    window: Option<AnyWindowHandle>,
    view: &WeakEntity<T>,
    show: impl FnOnce(&mut T, &mut Window) -> bool,
    cx: &mut App,
) {
    let shown = window
        .and_then(|window| {
            cx.update_window(window, |_, window, cx| {
                view.update(cx, |view, _| show(view, window)).ok()
            })
            .ok()
            .flatten()
        })
        .unwrap_or(false);
    if !shown {
        let _ = view.update(cx, |_, cx| cx.notify());
    }
}

//! The description's clips: Steam ships its animated images as `<video
//! class="bb_img" autoplay muted loop playsinline poster=...>` (WebM, then
//! MP4), played inline at most as wide as the description. Each one shows
//! its poster, then plays through hydra-media's `Clip` (a decode thread,
//! frames at the drawn width) while it is on screen.
//!
//! An `<img>` can hold an AVIF sequence too, while the image crate decodes
//! its first frame only: a description image whose URL is an AVIF shows
//! that frame, then its file is read again (the image loader's disk cache)
//! and, when it is a sequence (`is_avif_sequence`), plays through the same
//! `Clip`, looping.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, IntoElement, ParentElement, Pixels, RenderImage,
    Styled, WeakEntity, Window, canvas, div, img, px,
};
use hydra_media::clip::is_avif_sequence;
use hydra_media::images::Source;

use super::GamePage;
use super::media::Img;
use crate::shared_frame::{ClipPlayback, ClipView};

enum Slot {
    Loading,
    Playing(ClipView),
    /// it failed, or it isn't an AVIF sequence: the poster stays
    Failed,
}

/// The `<img>`'s URL names an AVIF file (the path, before any query).
pub fn is_avif_url(src: &str) -> bool {
    let path = src.split(['?', '#']).next().unwrap_or(src);
    path.len() > 5 && path.as_bytes()[path.len() - 5..].eq_ignore_ascii_case(b".avif")
}

#[derive(Default)]
pub struct DescClips {
    slots: HashMap<String, Slot>,
}

impl DescClips {
    /// The clip under `key` (its poster in `poster`), `width` CSS px at
    /// most: the newest frame, else the poster. Starts it the first time.
    /// On software rendering, where every frame is drawn on the CPU, it
    /// starts only without a poster, and holds its first frame.
    pub fn element(
        &mut self,
        key: &str,
        src: &str,
        poster: Option<&Img>,
        width: f32,
        page: WeakEntity<GamePage>,
    ) -> AnyElement {
        if !self.slots.contains_key(key)
            && (poster.is_none() || !crate::theme::software_rendering())
        {
            self.start(key, src, width, page, false);
        }
        self.render(key, poster, width)
    }

    /// A description `<img>` whose URL is an AVIF, once its first frame
    /// (`still`) loaded: it plays when the file is a sequence (not on
    /// software rendering, where the still stays).
    pub fn avif_element(
        &mut self,
        key: &str,
        src: &str,
        still: &Img,
        width: f32,
        page: WeakEntity<GamePage>,
    ) -> AnyElement {
        if !self.slots.contains_key(key) && !crate::theme::software_rendering() {
            self.start(key, src, width, page, true);
        }
        self.render(key, Some(still), width)
    }

    fn render(&mut self, key: &str, poster: Option<&Img>, width: f32) -> AnyElement {
        let (frame, playback) = match self.slots.get(key) {
            Some(Slot::Playing(clip)) => (clip.image(), Some(clip.playback())),
            _ => (None, None),
        };
        // the poster's size (or the frame's) at most the column's width
        let (image, natural_w, aspect) = match (&frame, poster) {
            (Some(image), poster) => {
                let size = image.size(0);
                let (w, h) = (size.width.0 as f32, size.height.0.max(1) as f32);
                let natural = poster.map_or(w / crate::app::scale(), |p| p.width as f32);
                (Some(image.clone()), natural, w / h)
            }
            (None, Some(p)) => (Some(p.image.still()), p.width as f32, p.aspect()),
            (None, None) => (None, 0.0, 1.0),
        };
        let Some(image) = image else {
            return div().into_any_element();
        };
        // software rendering: it plays until its first frame, then holds it
        let playback = playback.filter(|_| frame.is_none() || !crate::theme::software_rendering());
        let w = natural_w.min(width);
        let h = w / aspect.max(0.01);
        div()
            .pt(px(8.))
            .pb(px(24.))
            .child(
                div()
                    .relative()
                    .w(px(w))
                    .h(px(h))
                    .child(img(image).w(px(w)).h(px(h)).rounded(px(5.)))
                    // on screen (inside every clip of its ancestors: the
                    // collapsed description, the page's viewport): it plays
                    .children(playback.map(|playback| {
                        canvas(
                            move |bounds: Bounds<Pixels>, window: &mut Window, cx| {
                                playback.set_on_screen(
                                    !crate::anim_image::paused(window, cx)
                                        && window.content_mask().bounds.intersects(&bounds),
                                    window,
                                );
                            },
                            |_, _, _, _| {},
                        )
                        // inset 0: an absolute box without insets sits at
                        // its static place, under the picture
                        .absolute()
                        .inset_0()
                        .size_full()
                    })),
            )
            .into_any_element()
    }

    /// Downloads the clip (the image loader's HTTP client and disk cache),
    /// then plays it at the drawn width; with `sequence_only`, only an AVIF
    /// sequence plays.
    fn start(
        &mut self,
        key: &str,
        src: &str,
        width: f32,
        page: WeakEntity<GamePage>,
        sequence_only: bool,
    ) {
        self.start_in(
            key,
            src,
            width,
            crate::shell::main_window,
            page,
            |p| &mut p.desc_clips,
            sequence_only,
        );
    }

    /// The clip under `key` for another window's page (Big Picture's
    /// description): started the first time (`host` holds these clips at
    /// `access`), then its newest frame (`None` until the first one, the
    /// caller draws the poster meanwhile) and the playback, which goes on
    /// while the caller says it's on screen. `None` while loading or after a
    /// failure.
    pub fn frame<T: 'static>(
        &mut self,
        key: &str,
        src: &str,
        width: f32,
        window: fn(&App) -> Option<AnyWindowHandle>,
        host: WeakEntity<T>,
        access: fn(&mut T) -> &mut DescClips,
    ) -> Option<(Option<Arc<RenderImage>>, Rc<ClipPlayback>)> {
        if !self.slots.contains_key(key) {
            self.start_in(key, src, width, window, host, access, false);
        }
        match self.slots.get(key) {
            Some(Slot::Playing(clip)) => Some((clip.image(), clip.playback())),
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start_in<T: 'static>(
        &mut self,
        key: &str,
        src: &str,
        width: f32,
        window: fn(&App) -> Option<AnyWindowHandle>,
        page: WeakEntity<T>,
        access: fn(&mut T) -> &mut DescClips,
        sequence_only: bool,
    ) {
        self.slots.insert(key.to_string(), Slot::Loading);
        let (key, src) = (key.to_string(), src.to_string());
        let max_width = (width * crate::app::scale()).ceil() as u32;
        crate::app::loader().run(move |http| {
            let source: Source = match src.strip_prefix("local:") {
                Some(path) => std::path::PathBuf::from(path).into(),
                None if src.starts_with("http") => src.clone().into(),
                None => std::path::PathBuf::from(&src).into(),
            };
            let bytes = hydra_media::images::fetch(http, &source);
            let still = sequence_only && bytes.as_deref().is_some_and(|b| !is_avif_sequence(b));
            crate::ui_thread::invoke(move |cx| {
                let _ = page.update(cx, |page, cx| {
                    let slot = match bytes {
                        Some(_) if still => Slot::Failed,
                        Some(bytes) => {
                            let view = cx.entity().downgrade();
                            let key = key.clone();
                            Slot::Playing(ClipView::start(
                                bytes,
                                max_width,
                                window,
                                view,
                                move |page, window| match access(page).slots.get_mut(&key) {
                                    Some(Slot::Playing(clip)) => clip.wake(window),
                                    _ => false,
                                },
                            ))
                        }
                        None => {
                            log::warn!("description clip: failed to load {src}");
                            Slot::Failed
                        }
                    };
                    access(page).slots.insert(key, slot);
                    cx.notify();
                });
            });
        });
    }

    /// The page closed: the clips stop and their frames leave the atlas.
    pub fn release(&mut self) {
        self.slots.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::is_avif_url;

    #[test]
    fn is_avif_url_handles_non_ascii_case_and_query() {
        assert!(!is_avif_url(
            "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1340140/extras/ドラクリオットロゴ（統合2）.png"
        ));
        assert!(is_avif_url("https://example.com/統合.AVIF?t=1"));
        assert!(!is_avif_url(".avif"));
    }
}

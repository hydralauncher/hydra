//! The description's clips: Steam ships its animated images as `<video
//! class="bb_img" autoplay muted loop playsinline poster=...>` (WebM, then
//! MP4), played inline at most as wide as the description. Each one shows
//! its poster, then plays through hydra-media's `Clip` (a decode thread,
//! frames at the drawn width) while it is on screen; frames that were
//! replaced leave the GPU atlas on the next render.
//!
//! An `<img>` can hold an AVIF sequence too, while the image crate decodes
//! its first frame only: a description image whose URL is an AVIF shows
//! that frame, then its file is read again (the image loader's disk cache)
//! and, when it is a sequence (`is_avif_sequence`), plays through the same
//! `Clip`, looping.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, IntoElement, ParentElement, Pixels, RenderImage, Styled, WeakEntity,
    Window, canvas, div, img, px,
};
use hydra_media::clip::{Clip, is_avif_sequence};
use hydra_media::images::Source;

use super::GamePage;
use super::media::Img;

enum Slot {
    Loading,
    Playing {
        clip: Arc<Clip>,
        current: Option<(Arc<RenderImage>, u32, u32)>,
    },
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
    retired: Vec<Arc<RenderImage>>,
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
        let clip = match self.slots.get_mut(key) {
            Some(Slot::Playing { clip, current }) => {
                if let Some(frame) = clip.take_frame() {
                    let (w, h) = (frame.width(), frame.height());
                    let image = Arc::new(RenderImage::new(vec![image::Frame::new(frame)]));
                    if let Some((old, _, _)) = current.replace((image, w, h)) {
                        self.retired.push(old);
                    }
                }
                Some(clip.clone())
            }
            _ => None,
        };
        let frame = match self.slots.get(key) {
            Some(Slot::Playing { current, .. }) => current.clone(),
            _ => None,
        };
        // the poster's size (or the frame's) at most the column's width
        let (image, natural_w, aspect) = match (&frame, poster) {
            (Some((image, w, h)), poster) => {
                let natural = poster.map_or(*w as f32 / crate::app::scale(), |p| p.width as f32);
                (Some(image.clone()), natural, *w as f32 / (*h).max(1) as f32)
            }
            (None, Some(p)) => (Some(p.image.still()), p.width as f32, p.aspect()),
            (None, None) => (None, 0.0, 1.0),
        };
        let Some(image) = image else {
            return div().into_any_element();
        };
        // software rendering: it plays until its first frame, then holds it
        let clip = clip.filter(|_| frame.is_none() || !crate::theme::software_rendering());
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
                    .children(clip.map(|clip| {
                        canvas(
                            move |bounds: Bounds<Pixels>, window: &mut Window, cx| {
                                if !crate::anim_image::paused(window, cx)
                                    && window.content_mask().bounds.intersects(&bounds)
                                {
                                    clip.seen();
                                }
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
        self.start_in(key, src, width, page, |p| &mut p.desc_clips, sequence_only);
    }

    /// The clip under `key` for another window's page (Big Picture's
    /// description): started the first time (`host` holds these clips at
    /// `access`), then its newest frame (`None` until the first one, the
    /// caller draws the poster meanwhile) and the clip, which plays while
    /// the caller marks it `seen()`. `None` while loading or after a
    /// failure.
    pub fn frame<T: 'static>(
        &mut self,
        key: &str,
        src: &str,
        width: f32,
        host: WeakEntity<T>,
        access: fn(&mut T) -> &mut DescClips,
    ) -> Option<(Option<Arc<RenderImage>>, Arc<Clip>)> {
        if !self.slots.contains_key(key) {
            self.start_in(key, src, width, host, access, false);
        }
        let Some(Slot::Playing { clip, current }) = self.slots.get_mut(key) else {
            return None;
        };
        if let Some(frame) = clip.take_frame() {
            let (w, h) = (frame.width(), frame.height());
            let image = Arc::new(RenderImage::new(vec![image::Frame::new(frame)]));
            if let Some((old, _, _)) = current.replace((image, w, h)) {
                self.retired.push(old);
            }
        }
        let frame = current.as_ref().map(|(image, _, _)| image.clone());
        Some((frame, clip.clone()))
    }

    fn start_in<T: 'static>(
        &mut self,
        key: &str,
        src: &str,
        width: f32,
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
                            let weak = cx.entity().downgrade();
                            let clip = Clip::start(bytes, max_width, move || {
                                let weak = weak.clone();
                                crate::ui_thread::invoke(move |cx| {
                                    let _ = weak.update(cx, |_, cx| cx.notify());
                                });
                            });
                            Slot::Playing {
                                clip: Arc::new(clip),
                                current: None,
                            }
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

    /// Frames no longer shown leave the GPU atlas.
    pub fn drop_retired(&mut self, window: &mut Window) {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }

    /// The page closed: the clips stop and their frames leave the atlas.
    pub fn release(&mut self, window: &mut Window) {
        for (_, slot) in self.slots.drain() {
            if let Slot::Playing {
                current: Some((image, _, _)),
                ..
            } = slot
            {
                let _ = window.drop_image(image);
            }
        }
        self.drop_retired(window);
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

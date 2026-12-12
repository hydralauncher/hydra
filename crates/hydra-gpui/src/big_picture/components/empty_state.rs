//! An empty state: the dotted pattern behind a round icon, a title, a
//! description and optional actions (or an illustration above the icon).

use gpui::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, SharedString,
    Styled, StyledImage, Window, div, img, prelude::*, px, relative,
};

use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

pub struct EmptyState {
    /// A phosphor icon name and size (the bold X when none is given). The
    /// icon box draws it at 32px whatever its size.
    pub icon: Option<&'static str>,
    pub illustration: Option<AnyElement>,
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub actions: Vec<AnyElement>,
}

impl EmptyState {
    pub fn new(title: impl Into<SharedString>) -> Self {
        EmptyState {
            icon: None,
            illustration: None,
            title: title.into(),
            description: None,
            actions: Vec::new(),
        }
    }

    /// An icon file name without the `bp-` prefix (`magnifying-glass-bold`).
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn illustration(mut self, el: AnyElement) -> Self {
        self.illustration = Some(el);
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    pub fn action(mut self, el: AnyElement) -> Self {
        self.actions.push(el);
        self
    }

    pub fn render(self, window: &mut Window) -> AnyElement {
        let scale = window.scale_factor();
        let has_illustration = self.illustration.is_some();
        let size = (256. * scale).round() as u32;
        let pattern = pattern(size, scale).image().map(|image| {
            img(ImageSource::Render(image))
                .absolute()
                .top(px(if has_illustration {
                    104. - 128.
                } else {
                    96. - 128.
                }))
                .left_0()
                .size(px(256.))
                .object_fit(ObjectFit::Fill)
        });
        // .empty-state__icon: 64px, --secondary at 75% over a 28px backdrop blur
        let icon = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .size(px(64.))
            .rounded_full()
            .bg(rgba8(20, 20, 20, 0.75))
            .border_1()
            .border_color(white(0.02))
            .backdrop_blur(px(28.))
            .child(super::icon(
                &format!("{}", self.icon.unwrap_or("x-bold")),
                32.,
                theme::text(),
            ));
        let visual_h = if has_illustration { 208. } else { 192. };
        let visual = div()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .w(px(256.))
            .min_h(px(visual_h))
            .children(pattern)
            .when_some(self.illustration, |d, el| {
                d.child(
                    div()
                        .relative()
                        .max_w(px(256.))
                        .max_h(px(200.))
                        .text_color(theme::text())
                        .child(el),
                )
            })
            .map(|d| {
                if has_illustration {
                    // centred over the illustration
                    d.child(
                        div()
                            .absolute()
                            .top(px(visual_h / 2. - 32.))
                            .left(px(128. - 32.))
                            .child(icon),
                    )
                } else {
                    d.child(icon)
                }
            });
        // Chromium composites the copy (z-index 3) above the icon's
        // backdrop-filter layer it overlaps, and the actions merge into that
        // layer: no opaque box under their text there, so it is grayscale
        // (a filled button's own background keeps its label LCD). Measured
        // on the lab's empty states (`component-lab@6300`, 1280x720).
        let copy = div()
            .compositing_layer()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme::spacing(2.)))
            .mt(px(if has_illustration { -44. } else { -60. }))
            .child(
                // Typography h2 with .empty-state__title
                div()
                    .text_color(theme::text())
                    .text_size(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(relative(1.25))
                    .text_center()
                    .child(self.title),
            )
            .when_some(self.description, |d, text| {
                d.child(
                    div()
                        .max_w(px(352.))
                        .text_color(theme::text_secondary())
                        .text_size(px(14.))
                        .line_height(relative(1.5))
                        .text_center()
                        .child(text),
                )
            });
        let has_actions = !self.actions.is_empty();
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .py(px(theme::spacing(4.)))
            .px(px(theme::spacing(2.)))
            .child(
                div()
                    .w_full()
                    .max_w(px(416.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(24.))
                    .child(visual)
                    .child(copy),
            )
            .when(has_actions, |d| {
                d.child(
                    div()
                        .compositing_layer()
                        .w_full()
                        .mt(px(24.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_center()
                        .gap(px(theme::spacing(1.5)))
                        .children(self.actions),
                )
            })
            .into_any_element()
    }
}

/// `.empty-state__pattern`: 1.25px dots of `--text-secondary` at 24% every
/// 16px, under a radial mask (1 at 26%, 0.82 at 46%, 0.22 at 72%, 0 at
/// 100% of the farthest corner), at opacity 0.42. Painted on the CPU: a
/// gradient's hard stop has no antialiasing in Chromium, so each dot is
/// the pixels whose centres are within 1.25px of the tile's centre.
fn pattern(size: u32, scale: f32) -> art::Art {
    art::art(&format!("bp-empty-state-pattern:{size}"), move |_| {
        let mut out = image::RgbaImage::new(size.max(1), size.max(1));
        let half = size as f32 / 2.;
        let corner = (2. * half * half).sqrt();
        let tile = 16. * scale;
        let dot = 1.25 * scale;
        let stops = [(0.26, 1.), (0.46, 0.82), (0.72, 0.22), (1., 0.)];
        let mask = |t: f32| -> f32 {
            if t <= stops[0].0 {
                return stops[0].1;
            }
            for pair in stops.windows(2) {
                let ((t0, a0), (t1, a1)) = (pair[0], pair[1]);
                if t <= t1 {
                    return a0 + (a1 - a0) * (t - t0) / (t1 - t0);
                }
            }
            0.
        };
        for (x, y, px) in out.enumerate_pixels_mut() {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            // background-position: center puts a tile's middle on the box's
            // middle: the tiles start half a tile in
            let offset = (size as f32 / 2. - tile / 2.) % tile;
            let (tx, ty) = (
                (cx - offset).rem_euclid(tile) - tile / 2.,
                (cy - offset).rem_euclid(tile) - tile / 2.,
            );
            if (tx * tx + ty * ty).sqrt() > dot {
                continue;
            }
            let d = ((cx - half).powi(2) + (cy - half).powi(2)).sqrt();
            let alpha = 0.24 * mask(d / corner) * 0.42;
            px.0 = [131, 131, 131, (alpha * 255.).round() as u8];
        }
        Some(Made::from(out))
    })
}

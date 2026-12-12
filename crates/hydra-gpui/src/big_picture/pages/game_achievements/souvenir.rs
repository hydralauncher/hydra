//! The souvenir viewer: the souvenir picture over the whole window (the
//! backdrop over the sidebar and the header), 86% of the viewport at most
//! (scaled up when smaller), on a navigation layer of its own that gives
//! the focus back when it closes. A press outside the picture closes it; B
//! closes it (the page's screen action).

use std::time::Instant;

use gpui::{
    AnyElement, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, Styled, StyledImage, Window, div, img, px,
};

use super::super::library::art::{self, Made};
use crate::big_picture::components::{backdrop::backdrop, css_shadow, window_portal};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::theme;
use crate::theme::rgba8;

const REGION_ID: &str = "game-achievements-souvenir-viewer";
const ITEM_ID: &str = "game-achievements-souvenir-viewer-image";
/// The share of the viewport the picture fills at most.
const FILL: f32 = 0.86;

pub struct Open {
    pub src: String,
    pub alt: String,
    /// The backdrop's 200ms fade starts here.
    pub since: Instant,
}

pub fn render(open: &Open, on_close: Handler, window: &mut Window) -> AnyElement {
    let viewport = window.viewport_size();
    let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
    let scale = window.scale_factor();
    // min(86% of the width / w, 86% of the height / h), up or down
    let (bw, bh) = (
        (vw * FILL * scale).round() as u32,
        (vh * FILL * scale).round() as u32,
    );
    let picture = art::picture(
        &format!("bp-ach-souvenir-viewer:{bw}x{bh}:{}", open.src),
        &open.src,
        move |image| Made::from(art::contain_fit(&image, bw, bh)),
    );
    // the backdrop: black 0 -> 0.7, 0.2s easeInOut
    let t = (open.since.elapsed().as_secs_f32() * 1000. / 200.).min(1.);
    if t < 1. {
        window.request_animation_frame();
    }
    let fade = crate::big_picture::motion::ease_in_out(t);
    let frame = picture.ready().map(|(image, (w, h))| {
        div()
            .id(SharedString::from(ITEM_ID))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .w(px(w as f32 / scale))
            .h(px(h as f32 / scale))
            .overflow_hidden()
            .rounded(px(16.))
            .bg(theme::surface())
            .shadow(vec![css_shadow(0., 24., 64., rgba8(0, 0, 0, 0.55))])
            // the frame's pointer-down isn't the overlay's own
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                img(ImageSource::Render(image))
                    .size_full()
                    .rounded(px(16.))
                    .object_fit(ObjectFit::Fill),
            )
    });
    let el = nav::elements::without_region(|| {
        Layer::new(REGION_ID)
            .root_region(REGION_ID)
            .initial_focus(ITEM_ID)
            .restore_focus_on_unmount(true)
            .scope(|| {
                Group::vertical(REGION_ID).scope(|| {
                    let stage = div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(frame.map(|frame| {
                            FocusItem::new(ITEM_ID)
                                .label(open.alt.clone())
                                .actions(nav::ItemActions {
                                    primary:
                                        hydra_bp_nav::item_actions::FocusItemPrimaryAction::Off,
                                    ..Default::default()
                                })
                                .wrap(frame)
                        }));
                    backdrop(fade, None)
                        .size_full()
                        .child(
                            div()
                                .id("game-achievements-souvenir-viewer-overlay")
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                    (on_close.0)(window, cx);
                                    window.refresh();
                                })
                                .child(stage),
                        )
                        .into_any_element()
                })
            })
    });
    window_portal(el, window)
}

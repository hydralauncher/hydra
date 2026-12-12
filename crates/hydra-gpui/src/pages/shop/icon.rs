use std::sync::Arc;

use gpui::{
    AnyElement, IntoElement, ParentElement, RenderImage, Rgba, Styled, StyledImage, div, img, px,
    svg,
};

use crate::assets::icon;

#[derive(Clone)]
pub enum Slot {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

pub fn glyph_name(icon_name: Option<&str>) -> &'static str {
    icon_name
        .and_then(crate::assets::octicon)
        .unwrap_or("octicons/apps")
}

pub fn collection_glyph(
    slot: Option<&Slot>,
    glyph: &'static str,
    side: f32,
    glyph_px: f32,
    radius: f32,
    color: Rgba,
) -> AnyElement {
    match slot {
        Some(Slot::Ready(image)) => img(image.clone())
            .size(px(side))
            .flex_none()
            .rounded(px(radius))
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element(),
        Some(Slot::Loading) => div().size(px(side)).flex_none().into_any_element(),
        _ => div()
            .size(px(side))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icon(glyph))
                    .size(px(glyph_px))
                    .flex_none()
                    .text_color(color),
            )
            .into_any_element(),
    }
}

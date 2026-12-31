use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, px};

use super::Info;
use crate::theme::{self, hex, rgba8};

const UP: u32 = 0x4ade80;
const DOWN: u32 = 0xff6b81;

/// The rank chip: ▲ / ▼ and the places moved; nothing without a previous
/// rank.
pub fn rank_chip(info: &Info) -> Option<AnyElement> {
    let delta = info.delta()?;
    let (color, bg) = if info.down {
        (DOWN, rgba8(255, 107, 129, 0.12))
    } else {
        (UP, rgba8(74, 222, 128, 0.12))
    };
    Some(
        div()
            .flex_none()
            .h(px(22.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .bg(bg)
            .text_color(hex(color))
            .text_size(px(theme::SMALL_SIZE))
            .font_weight(FontWeight::BOLD)
            .child(format!("{}{delta}", if info.down { "▼" } else { "▲" }))
            .into_any_element(),
    )
}

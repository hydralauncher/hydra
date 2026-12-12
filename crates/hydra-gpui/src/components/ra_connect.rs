//! The RetroAchievements connect banner: on a LaunchBox game that
//! RetroAchievements knows, while no Web API key is saved, the row asking to
//! connect: the 18px logo, the 12px prompt and the chevron in the muted
//! color, white with the prompt underlined on hover (0.2s ease); a click
//! opens Settings > Integrations. The game page's achievements section and
//! the achievements page's toolbar show it.

use gpui::{
    App, InteractiveElement, IntoElement, MotionDurationExt, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, img, millis, prelude::*, px, svg,
};
use serde_json::Value;

use crate::assets::icon;
use crate::theme::{self, ease, hex, white};

/// Whether the `retroAchievementsWebApiKey` preference is set.
pub fn connected() -> bool {
    crate::services::prefs::get()
        .get("retroAchievementsWebApiKey")
        .and_then(Value::as_str)
        .is_some_and(|key| !key.is_empty())
}

/// The banner shows for a LaunchBox game with a RetroAchievements game id,
/// while not connected.
pub fn wanted(shop: &str, ra_game_id: Option<i64>) -> bool {
    shop == "launchbox" && ra_game_id.is_some_and(|id| id != 0) && !connected()
}

/// The banner; `full_width` is the sidebar's (full width, 8px above and
/// below), else the toolbar's (its own width, no padding).
pub fn banner(id: &'static str, full_width: bool) -> impl IntoElement {
    let group: SharedString = format!("{id}-group").into();
    div()
        .id(id)
        .group(group.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .when(full_width, |d| d.w_full().py(px(8.)))
        .cursor_pointer()
        .on_click(|_, _, cx: &mut App| {
            crate::shell::navigate("/settings?tab=integrations", cx);
        })
        .child(
            img(SharedString::from("icons/retroachievements.png"))
                .size(px(18.))
                .flex_none()
                .object_fit(gpui::ObjectFit::Contain),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id}-text")))
                // the span shrinks and wraps, centered like the <button>'s text
                .min_w_0()
                .flex_shrink(1.)
                .text_center()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::MUTED))
                .group_hover(group.clone(), |s| s.text_color(white(1.0)).underline())
                .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                .child(crate::app::tr(
                    "achievement.connect_retroachievements_prompt",
                )),
        )
        .child(
            svg()
                .path(icon("chevron-right-16"))
                .size(px(16.))
                .flex_none()
                .text_color(hex(theme::MUTED))
                .group_hover(group, |s| s.text_color(white(1.0)))
                .transitions(|t| t.text_color(millis(200).with_easing(ease))),
        )
}

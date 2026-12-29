//! A custom game's notices, above the page's content: who can see the page,
//! and the save folder Hydra still needs.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, Window, div, px, svg,
};
use serde_json::Value;

use super::GamePage;
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex, white};

fn notice(
    glyph: &str,
    title: SharedString,
    description: Option<SharedString>,
    action: Option<AnyElement>,
) -> AnyElement {
    div()
        .w_full()
        .p(px(16.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(white(0.03))
        .flex()
        .items_center()
        .gap(px(16.))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(20.))
                .flex_none()
                .text_color(hex(theme::MUTED)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(theme::BODY_SIZE))
                        .line_height(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(theme::MUTED))
                        .child(title),
                )
                .children(description.map(|description| {
                    div()
                        .text_size(px(theme::HINT_SIZE))
                        .line_height(px(20.))
                        .text_color(hex(0xa6a8b2))
                        .child(description)
                })),
        )
        .children(action)
        .into_any_element()
}

/// "Only you can see this page", with what others see as its tooltip.
fn private_line(description: Option<SharedString>) -> AnyElement {
    let line = div()
        .id("custom-game-private")
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(16.))
        .text_color(hex(0xa6a8b2))
        .child(
            svg()
                .path(icon("lock-24"))
                .size(px(12.))
                .flex_none()
                .text_color(hex(0xa6a8b2)),
        )
        .child(tr("game_details.custom_game_private_title"));
    let line = match description {
        Some(text) => tooltip::attach(line, "custom-game-private", text, Place::Top),
        None => line,
    };
    div().flex().child(line).into_any_element()
}

impl GamePage {
    /// None for a game that is only on this computer.
    fn visibility_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (signed_in, has_cloud) = {
            let session = app::session(cx).read(cx);
            (session.signed_in, session.has_subscription)
        };
        if !signed_in {
            return None;
        }
        let game = self.entry.as_ref().map(|entry| &entry.game);
        if has_cloud {
            let on_profile = !["isHiddenFromOthers", "isConcealed"].iter().any(|flag| {
                game.and_then(|game| game.get(flag))
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            });
            return Some(private_line(
                on_profile.then(|| tr("game_details.custom_game_private_description")),
            ));
        }
        game?
            .get(hydra_core::custom_games_sync::BASELINE)
            .is_some_and(Value::is_object)
            .then(|| {
                notice(
                    "lock-24",
                    tr("game_details.custom_game_private_title"),
                    Some(tr("game_details.custom_game_expired_description")),
                    Some(
                        button("custom-game-renew", ButtonTheme::Cloud)
                            .label(tr("settings.renew_subscription"))
                            .on_click(|_, _, _| {
                                crate::services::checkout::open_checkout(Default::default())
                            })
                            .into_any_element(),
                    ),
                )
            })
    }

    /// The notices of a custom game's page.
    pub(super) fn render_custom_notices(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.route.shop != "custom" || !self.loaded {
            return None;
        }
        let save_folder = crate::cloud_save::panel::needs_save_folder().then(|| {
            notice(
                "ph-folder-open",
                tr("game_details.custom_game_save_folder_title"),
                Some(tr("game_details.custom_game_save_folder_description")),
                Some(crate::cloud_save::panel::choose_save_folder_button(
                    "custom-game-choose-save-folder",
                    tr("game_details.custom_game_choose_folder").to_string(),
                    window,
                )),
            )
        });
        let notices: Vec<AnyElement> = self
            .visibility_notice(cx)
            .into_iter()
            .chain(save_folder)
            .collect();
        (!notices.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(notices)
                .into_any_element()
        })
    }
}

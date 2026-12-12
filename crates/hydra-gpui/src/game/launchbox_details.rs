//! A classics page's Details (platform, genres, the region flags from its
//! SKUs with their names as tooltips), in the sidebar after the screenshots.

use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, div, img, px,
};

use super::GamePage;
use crate::app::tr;
use crate::theme::{self, hex};

/// A region's name; regions without their own key read as Asia.
fn region_name(region: &str) -> SharedString {
    tr(match region {
        "US" => "game_details.region_us",
        "EU" => "game_details.region_eu",
        "JP" => "game_details.region_jp",
        "KR" => "game_details.region_kr",
        _ => "game_details.region_asia",
    })
}

/// A row: the label on the left, the value on the right.
fn row(label: SharedString, value: AnyElement) -> gpui::Div {
    div()
        .flex()
        .justify_between()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .flex_none()
                .text_size(px(theme::SMALL_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .child(label),
        )
        .child(value)
}

impl GamePage {
    pub(super) fn render_launchbox_details(
        &mut self,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.route.shop != "launchbox" {
            return None;
        }
        let details = self.launchbox_details.clone()?;
        if !details.has_content() {
            return None;
        }
        let value = |text: String| {
            div()
                .min_w_0()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::BODY))
                .text_right()
                .child(text)
                .into_any_element()
        };
        let regions = details.regions();
        let content = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(
                details
                    .platform
                    .clone()
                    .map(|p| row(tr("game_details.platform"), value(p))),
            )
            .when(!details.genres.is_empty(), |d| {
                d.child(row(
                    tr("game_details.genres"),
                    value(details.genres.join(", ")),
                ))
            })
            .when(!regions.is_empty(), |d| {
                let flags = div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .children(regions.iter().map(|region| {
                        let id = format!("launchbox-flag-{region}");
                        crate::components::tooltip::attach(
                            div().id(SharedString::from(id.clone())).child(
                                img(SharedString::from(format!(
                                    "images/flags/{}.png",
                                    region.to_lowercase()
                                )))
                                .w(px(24.))
                                .h(px(13.5))
                                .rounded(px(4.)),
                            ),
                            id,
                            region_name(region),
                            crate::components::tooltip::Place::Top,
                        )
                    }))
                    .into_any_element();
                d.child(row(tr("game_details.regions"), flags))
            })
            .into_any_element();
        Some(self.section("launchbox", tr("game_details.details"), now, content, cx))
    }
}

use gpui::prelude::FluentBuilder;

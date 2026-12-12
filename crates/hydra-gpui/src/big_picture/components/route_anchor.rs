//! A sidebar row with an icon (a 24px glyph, or a game's 32px icon), a
//! label, an optional subtitle and the favorite heart.

use std::sync::Arc;

use gpui::{
    AnyElement, Div, InteractiveElement, IntoElement, ParentElement, RenderImage, SharedString,
    Stateful, Styled, div, img, prelude::*, px,
};
use hydra_bp_nav::FocusOverrides;

use super::icon;
use crate::big_picture::nav::{self, Handler, ItemActions, elements::FocusItem};
use crate::big_picture::theme;

pub enum AnchorIcon {
    /// A phosphor glyph at 24px.
    Glyph(&'static str),
    /// A game's icon at 32px; None until it loaded.
    Game(Option<Arc<RenderImage>>),
    /// A game without an icon URL: not a game icon, so it gets the empty
    /// 24px box and the 12px padding.
    Empty,
}

pub struct RouteAnchor {
    pub label: SharedString,
    pub icon: AnchorIcon,
    pub subtitle: Option<SharedString>,
    pub active: bool,
    pub favorite: bool,
    pub focus_id: String,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub actions: Option<ItemActions>,
    /// The row's navigation.
    pub on_click: Option<Handler>,
    /// The sidebar is collapsed: 48px wide, the icon alone.
    pub collapsed: bool,
}

/// The row's box: shared with the Power button.
pub fn anchor_box(
    id: &str,
    active: bool,
    game_icon: bool,
    with_subtitle: bool,
    collapsed: bool,
) -> Stateful<Div> {
    let focus_visible = nav::is_focus_visible(id);
    let pointer = nav::pointer_events() && !active;
    let pad = if game_icon { 8. } else { 12. };
    div()
        .id(SharedString::from(id.to_string()))
        .relative()
        .flex()
        .items_center()
        .gap(px(theme::spacing(3.)))
        .p(px(pad))
        .when(with_subtitle, |d| d.h(px(48.)).py(px(theme::SPACING_UNIT)))
        .rounded(px(theme::SPACING_UNIT))
        .map(|d| if collapsed { d.w(px(48.)) } else { d.w_full() })
        .text_color(if active {
            theme::primary()
        } else {
            theme::text()
        })
        .bg(if active {
            theme::secondary_hover()
        } else if focus_visible {
            theme::secondary()
        } else {
            crate::big_picture::theme::rgba8(20, 20, 20, 0.0)
        })
        // background-color 0.2s ease-in-out, box-shadow 0ms linear
        .transitions(|t| t.bg(super::ease_in_out_200()))
        .when(pointer, |d| d.hover(|s| s.bg(theme::secondary())))
        .when(focus_visible, |d| {
            // box-shadow: inset 0 0 0 1px var(--text-secondary)
            d.shadow(vec![
                gpui::BoxShadow::new(px(0.), px(0.), gpui::rgb_to_hsla(theme::text_secondary()))
                    .spread_radius(px(1.))
                    .inset(),
            ])
        })
}

impl RouteAnchor {
    fn focus_item(&mut self) -> FocusItem {
        let mut item = FocusItem::new(self.focus_id.clone()).label(self.label.to_string());
        if let Some(order) = self.navigation_order {
            item = item.navigation_order(order);
        }
        if let Some(overrides) = self.navigation_overrides.take() {
            item = item.navigation_overrides(overrides);
        }
        if let Some(actions) = self.actions.take() {
            item = item.actions(actions);
        }
        if let Some(click) = self.on_click.take().filter(|_| !self.active) {
            // the active row takes no clicks
            item = item.on_click(click);
        }
        item
    }

    /// Mounted but not drawn (a virtualized row off screen).
    pub fn declare(mut self, bounds: Option<gpui::Bounds<gpui::Pixels>>) {
        self.focus_item().declare(bounds);
    }

    pub fn render(mut self) -> AnyElement {
        let game_icon = matches!(self.icon, AnchorIcon::Game(_));
        let color = if self.active {
            theme::primary()
        } else {
            theme::text()
        };
        let icon_box = match std::mem::replace(&mut self.icon, AnchorIcon::Empty) {
            AnchorIcon::Glyph(name) => div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.))
                .child(icon(name, 24., color)),
            AnchorIcon::Empty => div().flex_none().size(px(24.)),
            AnchorIcon::Game(image) => div()
                .flex_none()
                .size(px(32.))
                .rounded(px(theme::SPACING_UNIT / 2.))
                .overflow_hidden()
                .children(image.map(|image| img(image).size(px(32.)).rounded(px(2.)))),
        };
        let item = self.focus_item();
        let anchor = anchor_box(
            &self.focus_id,
            self.active,
            game_icon,
            self.subtitle.is_some(),
            self.collapsed,
        )
        .child(icon_box)
        .when(!self.collapsed, |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(16.))
                            .truncate()
                            .child(self.label.clone()),
                    )
                    .children(self.subtitle.clone().map(|subtitle| {
                        div()
                            .text_color(theme::text_secondary())
                            .text_size(px(12.))
                            .line_height(px(14.))
                            .truncate()
                            .child(subtitle)
                    })),
            )
            .when(self.favorite, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .ml_auto()
                        .child(
                            gpui::svg()
                                .path(crate::assets::icon("bp-heart-straight-fill-18"))
                                .pixel_exact()
                                .size(px(18.))
                                .text_color(color),
                        ),
                )
            })
        });
        item.wrap(anchor).into_any_element()
    }
}

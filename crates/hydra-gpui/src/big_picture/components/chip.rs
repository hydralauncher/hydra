//! A label with an optional icon or color dot, in a solid (`--surface`) or
//! ghost box: static, pressable (`on_click`) or removable (`on_remove`,
//! with its close button). A focus item only when it has a `focus_id`.

use gpui::{
    AnyElement, Div, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, relative,
};
use hydra_bp_nav::FocusOverrides;

use super::{css, icon, outline};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Solid,
    Ghost,
}

pub struct Chip {
    /// The element id when there is no focus id (a chip in a list).
    pub key: SharedString,
    pub label: SharedString,
    pub color: Option<Rgba>,
    /// A phosphor icon name and size.
    pub icon: Option<(&'static str, f32)>,
    pub variant: Variant,
    pub on_click: Option<Handler>,
    pub on_remove: Option<Handler>,
    pub focus_id: Option<String>,
    pub navigation_overrides: Option<FocusOverrides>,
}

impl Chip {
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Chip {
            key: key.into(),
            label: label.into(),
            color: None,
            icon: None,
            variant: Variant::Solid,
            on_click: None,
            on_remove: None,
            focus_id: None,
            navigation_overrides: None,
        }
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }

    pub fn icon(mut self, name: &'static str, size: f32) -> Self {
        self.icon = Some((name, size));
        self
    }

    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    pub fn on_click(mut self, handler: Handler) -> Self {
        self.on_click = Some(handler);
        self
    }

    pub fn on_remove(mut self, handler: Handler) -> Self {
        self.on_remove = Some(handler);
        self
    }

    pub fn focus_id(mut self, id: impl Into<String>) -> Self {
        self.focus_id = Some(id.into());
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    pub fn render(self) -> AnyElement {
        let pointer = nav::pointer_events();
        let focus_visible = self.focus_id.as_deref().is_some_and(nav::is_focus_visible);
        // .chips__content
        let content = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(theme::spacing(2.)))
            .p(px(theme::SPACING_UNIT))
            .text_color(theme::text())
            .when_some(self.icon, |d, (name, size)| {
                d.child(div().flex().child(icon(name, size, theme::text())))
            })
            .when_some(self.color, |d, color| d.child(color_dot(color)))
            .child(
                // Typography body with .chips__content__label
                div()
                    .mt(px(theme::spacing(0.5)))
                    .text_size(px(14.))
                    .line_height(theme::normal_line_height(14.))
                    .whitespace_nowrap()
                    .child(self.label.clone()),
            );
        let element_id = self
            .focus_id
            .clone()
            .map(SharedString::from)
            .unwrap_or_else(|| self.key.clone());
        let mut chip = div()
            .id(element_id.clone())
            .relative()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(theme::SPACING_UNIT))
            .py(px(theme::SPACING_UNIT))
            .px(px(theme::spacing(2.)))
            .rounded(px(theme::spacing(2.)))
            .when(self.variant == Variant::Solid, |d| d.bg(theme::surface()))
            .child(content);
        if let Some(remove) = self.on_remove.clone() {
            // .chips__close-button
            let group: SharedString = format!("{element_id}-close").into();
            chip = chip.child(
                div()
                    .id(group.clone())
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .justify_center()
                    .mt(px(theme::spacing(0.5)))
                    .p(px(theme::SPACING_UNIT))
                    .rounded(px(theme::SPACING_UNIT))
                    .transitions(|t| t.bg(css(200, crate::theme::ease_in_out)))
                    .child(close_icon(&group, pointer))
                    .when(pointer, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(theme::secondary()))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                (remove.0)(window, cx);
                                window.refresh();
                            })
                    }),
            );
        }
        let chip = chip.when(focus_visible, |d| {
            d.child(outline(1., 2., theme::spacing(2.), theme::primary()))
        });
        let action = self.on_click.clone().or(self.on_remove.clone());
        match self.focus_id {
            Some(focus_id) => {
                let mut item = FocusItem::new(focus_id).label(self.label.to_string());
                if let Some(overrides) = self.navigation_overrides {
                    item = item.navigation_overrides(overrides);
                }
                if let Some(action) = action.clone() {
                    item = item.primary(action);
                }
                if let Some(click) = self.on_click {
                    item = item.on_click(click);
                }
                item.wrap(chip).into_any_element()
            }
            None => match self.on_click {
                Some(click) if pointer => chip
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        (click.0)(window, cx);
                        window.refresh();
                    })
                    .into_any_element(),
                _ => chip.into_any_element(),
            },
        }
    }
}

/// A color dot: an 11px circle.
pub fn color_dot(color: Rgba) -> Div {
    div().flex_none().size(px(11.)).rounded_full().bg(color)
}

/// The 14px X icon in the close button's color (`--text-secondary`,
/// `--primary` while the button is hovered, 200ms ease-in-out).
fn close_icon(group: &SharedString, pointer: bool) -> gpui::Stateful<gpui::Svg> {
    gpui::svg()
        .path(crate::assets::icon("bp-x"))
        .pixel_exact()
        .size(px(14.))
        .flex_none()
        .text_color(theme::text_secondary())
        .when(pointer, |s| {
            s.group_hover(group.clone(), |s| s.text_color(theme::primary()))
        })
        .id(SharedString::from(format!("{group}-icon")))
        .transitions(|t| t.text_color(css(200, crate::theme::ease_in_out)))
}

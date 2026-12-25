//! A small source label: a link or a button (a focus item), or static.

use gpui::{
    AnyElement, BoxShadow, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    div, prelude::*, px, relative,
};
use hydra_bp_nav::FocusOverrides;

use super::css;
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::theme::{black, rgba8, white};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

pub struct SourceAnchor {
    pub title: SharedString,
    pub size: Size,
    /// The focus item (a link or a button); `None` is the static label.
    pub focus_id: Option<String>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub on_click: Option<Handler>,
    pub selected: bool,
    /// A page stylesheet's own `.source-anchor { background-color }`
    /// (the catalogue card's `--secondary`).
    pub background: Option<gpui::Rgba>,
    pub text_size: f32,
}

impl SourceAnchor {
    pub fn new(title: impl Into<SharedString>) -> Self {
        SourceAnchor {
            title: title.into(),
            size: Size::Medium,
            focus_id: None,
            navigation_overrides: None,
            on_click: None,
            selected: false,
            background: None,
            text_size: 12.,
        }
    }

    /// A link or a button: a focus item.
    pub fn link(mut self, focus_id: impl Into<String>, on_click: Option<Handler>) -> Self {
        self.focus_id = Some(focus_id.into());
        self.on_click = on_click;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    /// See [`SourceAnchor::background`].
    pub fn background(mut self, color: gpui::Rgba) -> Self {
        self.background = Some(color);
        self
    }

    pub fn render(self) -> AnyElement {
        let is_link = self.focus_id.is_some();
        let focus_visible = self.focus_id.as_deref().is_some_and(nav::is_focus_visible);
        let pointer = nav::pointer_events();
        let (py, px_) = match self.size {
            Size::Small => (1., 2.),
            Size::Medium => (2., 3.),
            Size::Large => (3., 4.),
        };
        let drop = BoxShadow::new(px(0.), px(6.), black(0.05)).blur_radius(px(10. / 2.));
        let mut shadows = vec![];
        if self.selected {
            // inset 0 0 0 1px color-mix(primary 16%, transparent)
            shadows.push(
                BoxShadow::new(px(0.), px(0.), white(0.16))
                    .spread_radius(px(1.))
                    .inset(),
            );
        } else if focus_visible {
            shadows.push(BoxShadow::new(px(0.), px(0.), theme::primary()).spread_radius(px(1.)));
        }
        shadows.push(drop);
        let bg = if self.selected {
            // color-mix(surface 88%, primary 12%)
            rgba8(43, 43, 43, 1.)
        } else {
            self.background.unwrap_or_else(theme::surface)
        };
        let id: SharedString = self
            .focus_id
            .clone()
            .unwrap_or_else(|| format!("source-anchor-{}", self.title))
            .into();
        let anchor = div()
            .id(id.clone())
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .py(px(theme::spacing(py)))
            .px(px(theme::spacing(px_)))
            .rounded(px(theme::SPACING_UNIT))
            .border_t_1()
            .border_color(white(0.025))
            .shadow(shadows)
            .bg(bg)
            .transitions(|t| t.bg(css(150, crate::theme::ease_in_out)))
            .when(is_link && pointer, |d| {
                // color-mix(surface 90%, primary 10%)
                d.hover(|s| s.bg(rgba8(38, 38, 38, 1.)))
            })
            .child(
                div()
                    .text_size(px(self.text_size))
                    .line_height(theme::normal_line_height(self.text_size))
                    .text_color(if self.selected {
                        theme::text()
                    } else {
                        theme::primary_hover()
                    })
                    .child(self.title.clone()),
            );
        match self.focus_id {
            Some(focus_id) => {
                let mut item = FocusItem::new(focus_id).label(self.title.to_string());
                if let Some(overrides) = self.navigation_overrides {
                    item = item.navigation_overrides(overrides);
                }
                if let Some(click) = self.on_click {
                    item = item.on_click(click);
                }
                // the FocusItem's wrapper div around the link
                item.wrap(
                    div()
                        .id(SharedString::from(format!("{id}-wrapper")))
                        .child(anchor),
                )
                .into_any_element()
            }
            None => anchor.into_any_element(),
        }
    }
}

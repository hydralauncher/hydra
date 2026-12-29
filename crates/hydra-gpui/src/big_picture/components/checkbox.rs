//! A checkbox: a 16px box (the focus item) with an optional label and
//! secondary text, inline or as a full-width block row.

use std::rc::Rc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px, relative,
};
use hydra_bp_nav::{FocusOverrides, NavigationNodeState};

use super::{copy_size, css, outline};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;

/// Runs with the new checked state.
pub type OnChange = Rc<dyn Fn(bool, &mut Window, &mut App)>;

pub struct Checkbox {
    /// The focus item's id (also the element id).
    pub focus_id: String,
    pub label: Option<SharedString>,
    pub secondary_text: Option<SharedString>,
    pub checked: bool,
    pub block: bool,
    pub disabled: bool,
    pub navigation_overrides: Option<FocusOverrides>,
    pub on_change: Option<OnChange>,
    /// The block's width (`.catalogue-page__block-row > .checkbox` and the
    /// like give it one; `width: 100%` otherwise).
    pub width: Option<f32>,
}

impl Checkbox {
    pub fn new(focus_id: impl Into<String>, checked: bool) -> Self {
        Checkbox {
            focus_id: focus_id.into(),
            label: None,
            secondary_text: None,
            checked,
            block: false,
            disabled: false,
            navigation_overrides: None,
            on_change: None,
            width: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn secondary_text(mut self, text: impl Into<SharedString>) -> Self {
        self.secondary_text = Some(text.into());
        self
    }

    pub fn block(mut self, block: bool) -> Self {
        self.block = block;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn render(self) -> AnyElement {
        let pointer = nav::pointer_events() && !self.disabled;
        let focus_visible = nav::is_focus_visible(&self.focus_id);
        let checked = self.checked;
        let toggle = {
            let on_change = self.on_change.clone();
            Handler::new(move |window, cx| {
                if let Some(on_change) = &on_change {
                    on_change(!checked, window, cx);
                }
            })
        };
        let id = self.focus_id.clone();
        let box_size = copy_size::check(16.);
        let label_size = copy_size::label(14.);

        // .checkbox__input
        let input = div()
            .id(SharedString::from(id.clone()))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(box_size))
            .rounded(px(2.))
            .border_1()
            .border_color(theme::primary())
            .when(checked, |d| d.bg(theme::primary()))
            .transitions(|t| t.bg(css(200, crate::theme::ease_in_out)))
            .when(checked, |d| {
                // the check icon in --background, 14px in the 16px box
                d.child(super::icon("check-14", box_size - 2., theme::background()))
            });
        let mut item = FocusItem::new(id.clone())
            .label(
                self.label
                    .as_ref()
                    .map(|l| l.to_string())
                    .unwrap_or_default(),
            )
            .navigation_state(if self.disabled {
                NavigationNodeState::Disabled
            } else {
                NavigationNodeState::Active
            });
        if let Some(overrides) = self.navigation_overrides {
            item = item.navigation_overrides(overrides);
        }
        if !self.disabled {
            item = item.on_click(toggle.clone());
        }
        // the block row ignores clicks on the box itself
        let input = div()
            .id(SharedString::from(format!("{id}-box")))
            .flex_none()
            .child(item.wrap(input))
            .on_click(|_, _, cx| cx.stop_propagation());

        // .checkbox__copy
        let copy = (self.label.is_some() || self.secondary_text.is_some()).then(|| {
            div()
                .flex()
                .flex_col()
                .justify_center()
                .items_start()
                .min_w_0()
                .min_h(px(box_size))
                .text_color(theme::text())
                .when_some(self.label.clone(), |d, label| {
                    let toggle = toggle.clone();
                    d.child(
                        div()
                            .id(SharedString::from(format!("{id}-label")))
                            .flex()
                            .items_center()
                            .min_w_0()
                            .min_h(px(box_size))
                            .text_size(px(label_size))
                            .line_height(px(label_size * 16. / 14.))
                            .child(label)
                            .when(pointer, |d| {
                                d.cursor_pointer().on_click(move |_, window, cx| {
                                    cx.stop_propagation();
                                    (toggle.0)(window, cx);
                                    window.refresh();
                                })
                            }),
                    )
                })
                .when_some(self.secondary_text.clone(), |d, text| {
                    d.child(
                        div()
                            .min_w_0()
                            .opacity(0.5)
                            .text_size(px(copy_size::note(14.)))
                            .line_height(relative(1.4))
                            .child(text),
                    )
                })
        });

        let block = self.block;
        div()
            .id(SharedString::from(format!("{id}-checkbox")))
            .relative()
            .flex()
            .items_center()
            .justify_start()
            .gap(px(theme::spacing(2.)))
            .p(px(theme::spacing(2.)))
            .text_size(px(label_size))
            .line_height(theme::normal_line_height(label_size))
            .when(block, |d| {
                d.map(|d| match self.width {
                    Some(w) => d.w(px(w)),
                    None => d.w_full(),
                })
                .rounded(px(theme::spacing(2.)))
                .transitions(|t| t.bg(css(200, crate::theme::ease_in_out)))
                .when(focus_visible, |d| d.bg(theme::secondary()))
                .when(pointer, |d| d.hover(|s| s.bg(theme::secondary())))
            })
            .when(self.disabled, |d| d.opacity(0.5))
            .child(input)
            .children(copy)
            .when(focus_visible, |d| {
                d.child(outline(1., 2., theme::spacing(2.), theme::primary()))
            })
            .when(pointer, |d| {
                d.cursor_pointer().when(block, |d| {
                    d.on_click(move |_, window, cx| {
                        (toggle.0)(window, cx);
                        window.refresh();
                    })
                })
            })
            .into_any_element()
    }
}

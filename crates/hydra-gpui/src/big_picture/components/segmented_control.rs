//! A radio group drawn as a track of options, one focus item. A press picks
//! the next option (wrapping); left / right step through them while it is
//! focused (screen actions).

use std::rc::Rc;

use gpui::{
    AnyElement, App, BoxShadow, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px, relative,
};
use hydra_bp_nav::screen_actions::ScreenActionDefinition;
use hydra_bp_nav::{FocusOverrides, NavigationNodeState};

use super::css;
use crate::big_picture::nav::{self, Handler, ScreenActionSet, elements::FocusItem};
use crate::big_picture::theme;
use crate::theme::{black, rgba8, white};

/// Called with the picked option's value.
pub type OnValueChange = Rc<dyn Fn(&str, &mut Window, &mut App)>;

pub struct SegmentedControl {
    pub focus_id: String,
    pub label: Option<SharedString>,
    pub value: String,
    /// (value, label)
    pub options: Vec<(String, SharedString)>,
    pub disabled: bool,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub on_value_change: OnValueChange,
    /// An icon before each option's label (6px apart), by option index.
    pub option_icons: Vec<Option<(&'static str, f32)>>,
    /// Options as wide as their content (`flex: 1 0 auto`) in a track as
    /// wide as they are (a page's look).
    pub content_width: bool,
}

impl SegmentedControl {
    pub fn new(
        focus_id: impl Into<String>,
        value: impl Into<String>,
        options: Vec<(String, SharedString)>,
        on_value_change: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        SegmentedControl {
            focus_id: focus_id.into(),
            label: None,
            value: value.into(),
            options,
            disabled: false,
            navigation_order: None,
            navigation_overrides: None,
            on_value_change: Rc::new(on_value_change),
            option_icons: Vec::new(),
            content_width: false,
        }
    }

    /// See [`SegmentedControl::option_icons`].
    pub fn option_icons(mut self, icons: Vec<Option<(&'static str, f32)>>) -> Self {
        self.option_icons = icons;
        self
    }

    /// See [`SegmentedControl::content_width`].
    pub fn content_width(mut self, content: bool) -> Self {
        self.content_width = content;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn navigation_order(mut self, order: f64) -> Self {
        self.navigation_order = Some(order);
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    pub fn render(self) -> AnyElement {
        let pointer = nav::pointer_events() && !self.disabled;
        let focused = nav::is_focused(&self.focus_id);
        let focus_visible = nav::is_focus_visible(&self.focus_id);
        let selected = self
            .options
            .iter()
            .position(|(v, _)| *v == self.value)
            .unwrap_or(0);
        let values: Rc<Vec<String>> =
            Rc::new(self.options.iter().map(|(v, _)| v.clone()).collect());
        let pick = |index: usize| {
            let values = values.clone();
            let on_change = self.on_value_change.clone();
            Handler::new(move |window, cx| {
                if let Some(value) = values.get(index) {
                    on_change(value, window, cx);
                }
            })
        };

        // left / right pick the neighbouring option while focused
        if focused && !self.disabled {
            let mut actions = ScreenActionSet::default();
            if selected > 0 {
                actions.direction.left = Some(ScreenActionDefinition::Handler(pick(selected - 1)));
            }
            if selected + 1 < self.options.len() {
                actions.direction.right = Some(ScreenActionDefinition::Handler(pick(selected + 1)));
            }
            nav::screen_actions(format!("segmented-control-{}", self.focus_id), actions);
        }

        let id = self.focus_id.clone();
        let content_width = self.content_width;
        let icons = self.option_icons.clone();
        let options = self.options.iter().enumerate().map(|(index, (_, label))| {
            let is_selected = index == selected;
            let option_icon = icons.get(index).copied().flatten().map(|(name, size)| {
                super::icon(
                    name,
                    size,
                    if is_selected {
                        theme::text()
                    } else {
                        theme::text_secondary()
                    },
                )
            });
            let select = (!is_selected).then(|| pick(index));
            // the option's text box (a block) around an icon label's
            // inline-flex span (icon, gap 6, text; align-items center): the
            // span sits on the line's baseline, which an icon-first
            // inline-flex takes from the icon's bottom, so the line box is
            // the strut's rounded ascent / descent grown by the span (21px
            // for a 16px icon on 14px text where the span is 18)
            let line_box = icons.get(index).copied().flatten().map(|(_, size)| {
                let text = f32::from(theme::normal_line_height(14.));
                let span = text.max(size);
                let baseline = (span - size) / 2. + size;
                let (ascent, descent) = ((0.984f32 * 14.).round(), (0.292f32 * 14.).round());
                (
                    baseline.max(ascent) - baseline,
                    baseline.max(ascent) + (span - baseline).max(descent),
                )
            });
            div()
                .id(SharedString::from(format!("{id}-option-{index}")))
                .flex()
                .map(|d| {
                    if content_width {
                        d.flex_grow(1.).flex_shrink_0()
                    } else {
                        d.flex_1().flex_basis(px(0.))
                    }
                })
                .items_center()
                .justify_center()
                .gap(px(theme::spacing(2.)))
                .min_w_0()
                .py(px(theme::spacing(1.5)))
                .px(px(theme::spacing(3.)))
                .border_1()
                .border_color(gpui::transparent_black())
                .rounded(px(theme::spacing(1.5)))
                .text_color(theme::text_secondary())
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .when(is_selected, |d| {
                    d.border_color(theme::secondary_border())
                        .bg(theme::surface())
                        .text_color(theme::text())
                        .shadow(vec![
                            BoxShadow::new(px(0.), px(6.), black(0.16)).blur_radius(px(14. / 2.)),
                        ])
                })
                .transitions(|t| {
                    t.bg(css(200, crate::theme::ease_in_out))
                        .border_color(css(200, crate::theme::ease_in_out))
                        .text_color(css(200, crate::theme::ease_in_out))
                })
                .when(pointer, |d| {
                    d.cursor_pointer()
                        .when(!is_selected, |d| {
                            d.hover(|s| s.text_color(theme::text()).bg(white(0.03)))
                        })
                        .when_some(select, |d, select| {
                            d.on_click(move |_, window, cx| {
                                (select.0)(window, cx);
                                window.refresh();
                            })
                        })
                })
                .child({
                    let row = div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .children(option_icon)
                        .child(label.clone());
                    match line_box {
                        Some((top, height)) => div()
                            .min_w_0()
                            .h(px(height))
                            .pt(px(top))
                            .overflow_hidden()
                            .child(row)
                            .into_any_element(),
                        None => row.into_any_element(),
                    }
                })
        });
        let next = {
            let count = self.options.len();
            if count < 2 || self.disabled {
                Handler::new(|_, _| {})
            } else {
                pick((selected + 1) % count)
            }
        };
        let track = div()
            .id(SharedString::from(id.clone()))
            .relative()
            .flex()
            .items_stretch()
            .gap(px(theme::SPACING_UNIT))
            .when(!content_width, |d| d.w_full())
            .min_h(px(44.))
            .p(px(theme::SPACING_UNIT))
            .border_1()
            .border_color(theme::secondary_border())
            .rounded(px(theme::spacing(2.)))
            .bg(theme::background())
            .when(focus_visible, |d| {
                // color-mix(primary 45%, secondary-border); 0 0 0 1px primary 35%
                d.border_color(rgba8(255, 255, 255, 0.505)).shadow(vec![
                    BoxShadow::new(px(0.), px(0.), white(0.35)).spread_radius(px(1.)),
                ])
            })
            .transitions(|t| t.border_color(css(200, crate::theme::ease_in_out)))
            .children(options);
        let mut item = FocusItem::new(id)
            .navigation_state(if self.disabled {
                NavigationNodeState::Disabled
            } else {
                NavigationNodeState::Active
            })
            .primary(next);
        if let Some(order) = self.navigation_order {
            item = item.navigation_order(order);
        }
        if let Some(overrides) = self.navigation_overrides {
            item = item.navigation_overrides(overrides);
        }
        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .min_w_0()
            .text_color(theme::text())
            .when(self.disabled, |d| d.opacity(0.5))
            .when_some(self.label, |d, label| {
                d.child(
                    div()
                        .text_color(theme::text_secondary())
                        .text_size(px(12.))
                        .line_height(theme::normal_line_height(12.))
                        .child(label),
                )
            })
            .child(item.wrap(track))
            .into_any_element()
    }
}

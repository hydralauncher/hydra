//! A 44px (40 small, 48 large) button in six variants, with an optional
//! icon split from the label by a 1px rule, a spinner while loading, and
//! its focus item.

use gpui::{
    AnyElement, ElementTransform, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusOverrides, NavigationNodeState};

use super::{css, icon, outline_around_border};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Primary,
    Secondary,
    Tertiary,
    Rounded,
    Danger,
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Icon,
    Small,
    Medium,
    Large,
}

pub struct Button {
    pub focus_id: String,
    pub variant: Variant,
    pub size: Size,
    pub label: Option<SharedString>,
    /// A phosphor icon name and size.
    pub icon: Option<(&'static str, f32)>,
    pub icon_right: bool,
    pub loading: bool,
    pub disabled: bool,
    pub focusable: bool,
    pub navigation_overrides: Option<FocusOverrides>,
    pub navigation_order: Option<f64>,
    pub steal_focus_on_appear: bool,
    pub on_click: Option<Handler>,
    accept_mouse_in_gamepad_mode: bool,
    /// A custom color for a primary button.
    pub color: Option<Rgba>,
    /// A page's own `border-radius` / `font-size` for this button.
    pub radius: Option<f32>,
    pub font_size: f32,
    /// Inside a box that suppresses the navigation's auto-scroll.
    pub suppress_auto_scroll: bool,
    /// In a row whose children take `flex: 1`: the button stretches, and its
    /// label shrinks and wraps, centred.
    pub fill: bool,
    /// The icon is an asset under `assets/icons` (the Steam logo), not a
    /// `bp-` icon: name and size.
    pub icon_asset: Option<(&'static str, f32)>,
    /// A page's own `min-width` / `width: 100%` for this button.
    pub min_width: Option<f32>,
    pub full_width: bool,
    /// A page's own style on the label itself: its line height and colour,
    /// which the button's own colour and hover don't reach.
    pub label_style: Option<(f32, Rgba)>,
    /// A page's own focus outline colour (the emulator detail's: the
    /// primary colour, also on a danger button). None: the variant's.
    pub ring_color: Option<Rgba>,
    /// The asset icon turns once per this many ms (`animation: spin <ms>
    /// linear infinite` on the icon, the cloud saves' Refresh while it
    /// refreshes). None: still.
    pub icon_spin_ms: Option<f32>,
    /// The text color of a primary button with a custom `color`; None: the
    /// contrast color of `color` (see [`contrast_text`]), else
    /// `var(--background)`.
    pub custom_text_color: Option<Rgba>,
    /// A page's own size for an icon button (`width / height: 32px`).
    pub icon_square: Option<f32>,
}

/// The text color over `color`: `var(--primary)` (white) or
/// `var(--background)`, by WCAG contrast.
fn contrast_text(color: Rgba) -> Rgba {
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let hex = format!(
        "#{:02x}{:02x}{:02x}",
        byte(color.color.red),
        byte(color.color.green),
        byte(color.color.blue)
    );
    match hydra_core::dominant_color::contrast_text_color(Some(&hex)) {
        hydra_core::dominant_color::ContrastText::Light => theme::primary(),
        hydra_core::dominant_color::ContrastText::Dark => theme::background(),
    }
}

impl Button {
    pub fn new(focus_id: impl Into<String>, label: impl Into<SharedString>) -> Self {
        Button {
            focus_id: focus_id.into(),
            variant: Variant::Primary,
            size: Size::Medium,
            label: Some(label.into()),
            icon: None,
            icon_right: false,
            loading: false,
            disabled: false,
            focusable: true,
            navigation_overrides: None,
            navigation_order: None,
            steal_focus_on_appear: false,
            on_click: None,
            accept_mouse_in_gamepad_mode: false,
            color: None,
            radius: None,
            font_size: super::copy_size::label(14.),
            suppress_auto_scroll: false,
            fill: false,
            icon_asset: None,
            min_width: None,
            full_width: false,
            label_style: None,
            ring_color: None,
            icon_spin_ms: None,
            custom_text_color: None,
            icon_square: None,
        }
    }

    /// See [`Button::icon_square`].
    pub fn icon_square(mut self, size: f32) -> Self {
        self.icon_square = Some(size);
        self
    }

    /// See [`Button::icon_spin_ms`].
    pub fn icon_spin(mut self, period_ms: Option<f32>) -> Self {
        self.icon_spin_ms = period_ms;
        self
    }

    /// See [`Button::ring_color`].
    pub fn ring_color(mut self, color: Rgba) -> Self {
        self.ring_color = Some(color);
        self
    }

    /// See [`Button::fill`].
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Takes the focus when the button appears.
    pub fn steal_focus_on_appear(mut self, steal: bool) -> Self {
        self.steal_focus_on_appear = steal;
        self
    }

    /// See [`Button::icon_asset`].
    pub fn icon_asset(mut self, name: &'static str, size: f32) -> Self {
        self.icon_asset = Some((name, size));
        self
    }

    /// A page's `min-width` for this button.
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = Some(width);
        self
    }

    /// The label's own `font-size`, `line-height` and `color`.
    pub fn label_style(mut self, size: f32, line_height: f32, color: Rgba) -> Self {
        self.font_size = super::copy_size::label(size);
        self.label_style = Some((line_height.max(self.font_size * 1.185), color));
        self
    }

    /// A page's `width: 100%` for this button.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// The power menu confirmation's buttons: 8px corners, 16px text (their
    /// `min-height: 36px` is under the 44px height).
    pub fn power_style(mut self) -> Self {
        self.radius = Some(8.);
        self.font_size = 16.;
        self
    }

    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn icon(mut self, name: &'static str, size: f32) -> Self {
        self.icon = Some((name, size));
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: Handler) -> Self {
        self.on_click = Some(handler);
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    pub fn accept_mouse_in_gamepad_mode(mut self) -> Self {
        self.accept_mouse_in_gamepad_mode = true;
        self
    }

    pub fn render(self, window: &mut Window) -> AnyElement {
        let focus_visible = nav::is_focus_visible(&self.focus_id);
        let pointer = nav::pointer_events();
        let disabled = self.disabled || self.loading;
        let custom = self.color.unwrap_or_else(theme::primary);
        // (text color, background, hover background, border)
        let (color, bg, hover_bg, border): (Rgba, Option<Rgba>, Option<Rgba>, Option<Rgba>) =
            match self.variant {
                Variant::Primary => (
                    // the custom text color, else the contrast color of a
                    // custom color, else var(--background)
                    self.custom_text_color
                        .or_else(|| self.color.map(contrast_text))
                        .unwrap_or_else(theme::background),
                    Some(custom),
                    Some(if self.color.is_some() {
                        crate::theme::mix(custom, crate::big_picture::theme::white(1.), 0.2)
                    } else {
                        theme::primary_hover()
                    }),
                    None,
                ),
                Variant::Secondary => (
                    theme::text(),
                    Some(theme::secondary()),
                    Some(theme::secondary_hover()),
                    Some(theme::secondary_border()),
                ),
                Variant::Tertiary => (
                    theme::text(),
                    Some(theme::tertiary()),
                    Some(theme::tertiary_hover()),
                    Some(theme::tertiary_border()),
                ),
                Variant::Rounded => (
                    theme::text(),
                    None,
                    Some(theme::secondary()),
                    Some(theme::secondary_border()),
                ),
                Variant::Danger => (
                    theme::error(),
                    Some(theme::error_background()),
                    Some(theme::error_hover()),
                    Some(theme::error_border()),
                ),
                Variant::Link => (theme::text(), None, None, None),
            };
        let ring = match self.variant {
            _ if self.ring_color.is_some() => self.ring_color,
            Variant::Danger => Some(theme::error()),
            Variant::Tertiary | Variant::Link => None,
            _ => Some(theme::primary()),
        };
        let radius = self.radius.unwrap_or(if self.variant == Variant::Rounded {
            theme::spacing(2.)
        } else {
            theme::SPACING_UNIT
        });
        let height = super::copy_size::field(match self.size {
            Size::Small => 40.,
            Size::Large => 48.,
            Size::Icon => self.icon_square.unwrap_or(44.),
            Size::Medium => 44.,
        });
        // 16.59px for the usual sizes, more once the text is taller
        let line_height = (self.font_size * 1.185).max(16.59);

        // the icon's container (with its 1px rule toward the label). A
        // button without a label draws the icon as its text, with no
        // container and no rule (the rule would reach 16px past the icon,
        // out of the box).
        let has_label = self.label.is_some();
        let rule_side = |d: gpui::Div| {
            if !has_label {
                return d;
            }
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(px(1.))
                    .bg(color)
                    .opacity(0.2)
                    .map(|r| {
                        if self.icon_right {
                            r.left(px(-theme::spacing(4.)))
                        } else {
                            r.right(px(-theme::spacing(4.)))
                        }
                    }),
            )
        };
        let icon_box = if self.loading {
            // the loading icon turns once a second, linear
            window.request_animation_frame();
            let turn = ((crate::big_picture::motion::clock_ms() % 1000.) / 1000.) as f32;
            Some(rule_side(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .py(px(theme::spacing(2.)))
                    .child(
                        div()
                            .size(px(20.))
                            .transform(ElementTransform::rotate_degrees(turn * 360.))
                            .child(icon("spinner", 20., color)),
                    ),
            ))
        } else if let Some((name, size)) = self.icon_asset {
            let spin = self.icon_spin_ms.filter(|ms| *ms > 0.).map(|ms| {
                window.request_animation_frame();
                ((crate::big_picture::motion::clock_ms() % f64::from(ms)) / f64::from(ms)) as f32
            });
            Some(rule_side(
                div()
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .py(px(theme::spacing(2.)))
                    .child(
                        div()
                            .flex_none()
                            .size(px(size))
                            .when_some(spin, |d, turn| {
                                d.transform(ElementTransform::rotate_degrees(turn * 360.))
                            })
                            .child(
                                gpui::svg()
                                    .path(crate::assets::icon(name))
                                    .pixel_exact()
                                    .size(px(size))
                                    .flex_none()
                                    .text_color(color),
                            ),
                    ),
            ))
        } else {
            self.icon.map(|(name, size)| {
                rule_side(
                    div()
                        .relative()
                        .flex()
                        .when(self.fill, |d| d.flex_none())
                        .items_center()
                        .justify_center()
                        .h_full()
                        .py(px(theme::spacing(2.)))
                        .child(icon(name, size, color)),
                )
            })
        };
        let show_label = self.label.is_some();
        let fill = self.fill;
        let label = self.label.clone().map(|label| {
            if fill {
                // the label in a stretched button: `width: 100%` takes
                // the room the icon leaves, shrinks (the flex item's
                // min-width: 0) and wraps
                return div()
                    .min_w_0()
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .text_center()
                    .text_size(px(self.font_size))
                    .line_height(px(line_height))
                    .font_weight(FontWeight::NORMAL)
                    .child(label);
            }
            div()
                .flex()
                .items_center()
                .justify_center()
                // the label at `width: 100%`: in a full-width button it
                // takes the room the icon leaves (the text centred there)
                .when(self.full_width, |d| d.flex_1().min_w_0())
                .h_full()
                .py(px(theme::spacing(2.)))
                .text_size(px(self.font_size))
                .line_height(px(line_height))
                .font_weight(FontWeight::NORMAL)
                .whitespace_nowrap()
                .when_some(self.label_style, |d, (line_height, color)| {
                    d.line_height(px(line_height)).text_color(color)
                })
                .when(self.variant == Variant::Link, |d| {
                    d.underline().line_height(theme::normal_line_height(14.))
                })
                .child(label)
        });

        let id = SharedString::from(self.focus_id.clone());
        let mut el = div()
            .id(id)
            .relative()
            .flex()
            .map(|d| {
                if fill {
                    // flex: 1 (1 1 0%)
                    d.flex_1().min_w_0()
                } else {
                    d.flex_none()
                }
            })
            .items_center()
            .justify_center()
            .gap(px(theme::spacing(8.)))
            .h(px(height))
            .map(|d| match self.size {
                Size::Icon => d.w(px(height)),
                _ if self.variant == Variant::Link => d,
                _ => d.px(px(theme::spacing(4.))),
            })
            .when_some(self.min_width, |d, w| d.min_w(px(w)))
            .when(self.full_width, |d| d.w_full())
            .rounded(px(radius))
            .text_color(color)
            .when_some(bg, |d, bg| d.bg(bg))
            .when_some(border, |d, border| d.border_1().border_color(border))
            .transitions(|t| {
                t.bg(css(250, crate::theme::ease_in_out))
                    .text_color(css(250, crate::theme::ease_in_out))
            })
            .when(self.variant == Variant::Link, |d| {
                d.opacity(if focus_visible { 1. } else { 0.8 })
            })
            .when(disabled, |d| d.opacity(0.5))
            // an icon-only button fades as one picture (an opacity group:
            // the icon over its own background, then 0.5)
            .when(disabled && !has_label, |d| d.opacity_group())
            // the spinning icon is a composited layer: the button's opacity
            // applies in the compositor and its text keeps LCD antialiasing
            .when(self.loading, |d| d.composited_opacity());
        if pointer && !disabled {
            el = el.cursor_pointer();
            if let Some(hover_bg) = hover_bg {
                el = el.hover(move |s| s.bg(hover_bg));
            }
            if self.variant == Variant::Link {
                el = el.hover(|s| s.opacity(1.));
            }
        }
        let icon_right = self.icon_right;
        let el = match (icon_box, label) {
            (Some(icon_box), Some(label)) if icon_right => el.child(label).child(icon_box),
            (Some(icon_box), Some(label)) => el.child(icon_box).child(label),
            (Some(icon_box), None) => el.child(icon_box),
            (None, Some(label)) => el.child(label),
            (None, None) => el,
        };
        let _ = show_label;
        let el = el.when(focus_visible, |d| match ring {
            Some(ring) => d.child(outline_around_border(
                1.,
                2.,
                radius,
                if border.is_some() { 1. } else { 0. },
                ring,
            )),
            None => d,
        });

        let mut item = FocusItem::new(self.focus_id.clone())
            .label(
                self.label
                    .clone()
                    .map(|l| l.to_string())
                    .unwrap_or_default(),
            )
            .focusable(self.focusable)
            .navigation_state(if self.disabled {
                NavigationNodeState::Disabled
            } else {
                NavigationNodeState::Active
            })
            .steal_focus_on_appear(self.steal_focus_on_appear)
            .suppress_auto_scroll(self.suppress_auto_scroll);
        if let Some(overrides) = self.navigation_overrides {
            item = item.navigation_overrides(overrides);
        }
        if let Some(order) = self.navigation_order {
            item = item.navigation_order(order);
        }
        if self.accept_mouse_in_gamepad_mode {
            item = item.accept_mouse_in_gamepad_mode();
        }
        if let Some(click) = self.on_click.filter(|_| !disabled) {
            item = item.on_click(click);
        }
        item.wrap(el).into_any_element()
    }
}

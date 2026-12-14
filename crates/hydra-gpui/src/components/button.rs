//! The button, in a theme and a size.
//!
//! padding 8px 16px, min-height 40px, radius 8px, a 1px border, every
//! property eased over 0.2s; 0.7 opacity while pressed, 0.5 and a
//! `not-allowed` cursor when disabled. `small`: 28px, 0 10px, 6px radius,
//! 12px text. Otherwise the text is 13.33px, and black on the primary
//! button.

use gpui::{
    AnyElement, ElementId, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient,
    millis, px, svg,
};

use crate::assets::icon;
use crate::custom_theme::{apply, slot};
use crate::theme::{self, ease, hex, rgba8, white};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonTheme {
    #[default]
    Primary,
    Outline,
    Dark,
    Danger,
    Warning,
    Cloud,
}

/// A button. Add children (`label`, `glyph`) and `.on_click` like any element.
pub struct Button {
    id: ElementId,
    theme: ButtonTheme,
    small: bool,
    disabled: bool,
    /// The custom theme's slot for this button in its context (else the
    /// variant's, `button-outline` …).
    theme_slot: Option<&'static str>,
    children: Vec<AnyElement>,
    /// The caller's styles (`.w(px(40.)).px_0()` before `on_click`), over
    /// the button's own: on the visible button, also when a theme's
    /// animation wraps it in a box of its own.
    overrides: gpui::StyleRefinement,
}

pub fn button(id: impl Into<ElementId>, theme: ButtonTheme) -> Button {
    Button {
        id: id.into(),
        theme,
        small: false,
        disabled: false,
        theme_slot: None,
        children: Vec::new(),
        overrides: gpui::StyleRefinement::default(),
    }
}

impl Button {
    /// `button.button.button--<theme>` in a custom theme.
    fn slot(theme: ButtonTheme) -> Option<&'static str> {
        match theme {
            ButtonTheme::Primary => Some(slot::BUTTON_PRIMARY),
            ButtonTheme::Outline => Some(slot::BUTTON_OUTLINE),
            ButtonTheme::Dark => Some(slot::BUTTON_DARK),
            ButtonTheme::Danger => Some(slot::BUTTON_DANGER),
            ButtonTheme::Warning | ButtonTheme::Cloud => None,
        }
    }

    /// Where this button sits in a context of its own
    /// (`.hero-panel-actions__action`, `.pagination__button`, …): the custom
    /// theme's slot for it. Call before `label` / `glyph`.
    pub fn theme_slot(mut self, slot: &'static str) -> Self {
        self.theme_slot = Some(slot);
        self
    }

    fn own_slot(&self) -> Option<&'static str> {
        self.theme_slot.or(Self::slot(self.theme))
    }

    /// A custom theme colors this button's text (its labels then take the
    /// button's color, which its hover style may change).
    fn theme_colors_text(slot: Option<&'static str>) -> bool {
        slot.is_some_and(|slot| {
            apply::text_color(slot).is_some()
                || crate::custom_theme::with_style(slot, hydra_theme::State::Hover, |s| {
                    s.color.is_some()
                })
                .unwrap_or(false)
        })
    }

    /// `foreground` for this button's slot.
    fn own_foreground(&self) -> gpui::Rgba {
        self.own_slot()
            .and_then(apply::text_color)
            .unwrap_or_else(|| Self::native_foreground(self.theme, self.disabled))
    }

    /// The glyph's color: the theme's `svg` / `.octicon` rules inside this
    /// button's slot, else its text color.
    fn own_glyph(&self) -> gpui::Rgba {
        self.own_slot()
            .and_then(apply::icon_color)
            .unwrap_or_else(|| Self::native_foreground(self.theme, self.disabled))
    }

    fn native_foreground(theme: ButtonTheme, disabled: bool) -> gpui::Rgba {
        match theme {
            ButtonTheme::Primary if disabled => rgba8(16, 16, 16, 0.3),
            ButtonTheme::Primary => hex(0x000000),
            ButtonTheme::Warning => hex(theme::WARNING),
            _ => hex(theme::MUTED),
        }
    }

    pub fn small(mut self, small: bool) -> Self {
        self.small = small;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The text color this theme uses (for icons drawn next to the label).
    pub fn foreground(theme: ButtonTheme, disabled: bool) -> gpui::Rgba {
        Self::slot(theme)
            .and_then(apply::text_color)
            .unwrap_or_else(|| Self::native_foreground(theme, disabled))
    }

    /// The text size `label` uses, and its color: `None` when a custom
    /// theme colors the button's text, which a label then inherits (with
    /// the theme's hover color). For a label built by hand (an animated
    /// one); call after `small`, `disabled` and `theme_slot`.
    pub fn label_style(&self) -> (f32, Option<gpui::Rgba>) {
        let size = self
            .own_slot()
            .and_then(apply::font_size)
            .unwrap_or(if self.small {
                theme::SMALL_SIZE
            } else {
                theme::BUTTON_SIZE
            });
        let inherit = Self::theme_colors_text(self.own_slot());
        (size, (!inherit).then(|| self.own_foreground()))
    }

    /// The color `glyph` paints with, for an icon drawn by hand.
    pub fn glyph_color(&self) -> gpui::Rgba {
        self.own_glyph()
    }

    /// A text label in the button's color and size.
    pub fn label(mut self, text: impl Into<SharedString>) -> Self {
        let (size, color) = self.label_style();
        self.children.push(
            div()
                .text_size(px(size))
                .whitespace_nowrap()
                .when_some(color, |d, color| d.text_color(color))
                .child(text.into())
                .into_any_element(),
        );
        self
    }

    /// `label` that ends in "…" when the button is narrower than it (the
    /// game options' buttons).
    pub fn label_truncated(mut self, text: impl Into<SharedString>) -> Self {
        let (size, color) = self.label_style();
        self.children.push(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(px(size))
                .whitespace_nowrap()
                .when_some(color, |d, color| d.text_color(color))
                .child(text.into())
                .into_any_element(),
        );
        self
    }

    /// An icon from assets/icons in the button's color.
    pub fn glyph(mut self, name: &str, size: f32) -> Self {
        // an svg paints with its own color only (none is inherited)
        self.children.push(
            svg()
                .path(icon(name))
                .size(px(size))
                .flex_none()
                .text_color(self.own_glyph())
                .into_any_element(),
        );
        self
    }

    /// `glyph` turned by `angle` radians (the spinning "sync" while loading).
    pub fn glyph_rotated(mut self, name: &str, size: f32, angle: f32) -> Self {
        self.children.push(
            svg()
                .path(icon(name))
                .size(px(size))
                .flex_none()
                .text_color(self.own_glyph())
                .with_transformation(gpui::Transformation::rotate(gpui::radians(angle)))
                .into_any_element(),
        );
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    /// The finished element, with `on_click` only when enabled.
    pub fn on_click(
        self,
        handler: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        let disabled = self.disabled;
        let el = self.build();
        if disabled {
            el
        } else {
            // Tab reaches it, Enter / Space press it
            crate::components::focus::keyboard_button(el.on_click(handler))
        }
    }

    pub fn build(mut self) -> gpui::Stateful<gpui::Div> {
        let (theme, small, disabled) = (self.theme, self.small, self.disabled);
        let own_slot = self.own_slot();
        let foreground = self.own_foreground();
        let id = self.id.clone();
        let overrides = std::mem::take(&mut self.overrides);
        let base = div()
            .id(self.id)
            .min_h(px(if small { 28. } else { 40. }))
            .px(px(if small { 10. } else { 16. }))
            .when(!small, |d| d.py(px(8.)))
            .rounded(px(if small { 6. } else { 8. }))
            .border_1()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(if small { 6. } else { 8. }))
            .transitions(|t| {
                crate::custom_theme::apply::eased(
                    {
                        t.bg(millis(200).with_easing(ease))
                            .border_color(millis(200).with_easing(ease))
                            .opacity(millis(200).with_easing(ease))
                    },
                    own_slot.unwrap_or_default(),
                )
            })
            .map(|d| {
                if disabled {
                    d.opacity(theme::DISABLED_OPACITY)
                        .cursor(gpui::CursorStyle::OperationNotAllowed)
                } else {
                    // an unset opacity transitions as 1 (the vendored GPUI's
                    // CSS initial values, HYDRA-PATCHES.md)
                    // one active style: the theme's :active over the press
                    // dim (a second .active() would replace the first)
                    d.cursor_pointer().active(move |s| {
                        let s = s.opacity(theme::ACTIVE_OPACITY);
                        match own_slot {
                            Some(slot) => apply::active(s, slot),
                            None => s,
                        }
                    })
                }
            });
        let themed = match theme {
            ButtonTheme::Primary => {
                base.border_color(white(0.0))
                    .bg(hex(theme::MUTED))
                    .when(!disabled, |d| {
                        d.hover(move |s| {
                            apply::hover(s.bg(hex(0xdadbe1)), own_slot.unwrap_or_default())
                        })
                    })
            }
            ButtonTheme::Outline => base
                .border_color(theme::border())
                .bg(white(0.0))
                .when(!disabled, |d| {
                    d.hover(move |s| apply::hover(s.bg(white(0.1)), own_slot.unwrap_or_default()))
                }),
            ButtonTheme::Dark => base
                .border_color(white(0.0))
                .bg(hex(theme::DARK_BACKGROUND))
                .when(!disabled, |d| {
                    apply::with_hover(d, own_slot.unwrap_or_default())
                }),
            ButtonTheme::Danger => base
                .border_color(white(0.0))
                .bg(hex(theme::DANGER))
                .hover(move |s| apply::hover(s.bg(hex(0xb3203f)), own_slot.unwrap_or_default())),
            ButtonTheme::Warning => base
                .border_color(rgba8(255, 193, 7, 0.3))
                .bg(rgba8(255, 193, 7, 0.1))
                .when(!disabled, |d| d.hover(|s| s.bg(rgba8(255, 193, 7, 0.18)))),
            // linear-gradient(133deg, #14b9bb, #0a86d9), an inner glow and,
            // on hover, brightness(1.12) plus an outer glow.
            ButtonTheme::Cloud => base
                .border_color(hex(0x3dd6e9))
                .bg(linear_gradient(
                    133.,
                    linear_color_stop(hex(0x14b9bb), 0.),
                    linear_color_stop(hex(0x0a86d9), 1.),
                ))
                // the inner glow (14px, #1debe1 at .17)
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(0.), rgba8(0x1d, 0xeb, 0xe1, 0.17))
                        .blur_radius(px(14.))
                        .inset(),
                ])
                .when(!disabled, |d| {
                    // hover: brighter, an 18px inner glow at .3 and a 10px
                    // outer glow (#1dcceb at .2)
                    d.hover(|s| {
                        s.bg(linear_gradient(
                            133.,
                            linear_color_stop(hex(0x16cfd1), 0.),
                            linear_color_stop(hex(0x0b96f3), 1.),
                        ))
                        .shadow(vec![
                            gpui::BoxShadow::new(px(0.), px(0.), rgba8(0x1d, 0xeb, 0xe1, 0.3))
                                .blur_radius(px(18.))
                                .inset(),
                            gpui::BoxShadow::new(px(0.), px(0.), rgba8(0x1d, 0xcc, 0xeb, 0.2))
                                .blur_radius(px(10.)),
                        ])
                    })
                }),
        };
        let themed = match own_slot {
            Some(slot) => {
                let radius = if small { 6. } else { 8. };
                apply::boxed(
                    apply::text(
                        apply::surface(themed.text_color(foreground), slot, radius),
                        slot,
                    ),
                    slot,
                    apply::BoxProps::INNER_HEIGHT,
                )
            }
            None => themed,
        };
        let el = themed.children(self.children);
        let el = match own_slot {
            Some(slot) => apply::over(el, slot, if small { 6. } else { 8. }),
            None => el,
        };
        // a theme's `animation` on the button (a glow, an entrance pop): the
        // button animates inside a box of its own id, which takes the
        // caller's handlers and layout and lets the button fill it
        let restyled = |mut el: gpui::Stateful<gpui::Div>| {
            el.style().refine(&overrides);
            el
        };
        match own_slot.filter(|slot| apply::animated(slot)) {
            Some(slot) => div().id(id).flex().flex_none().child(apply::animate(
                restyled(el.size_full()),
                slot,
                "theme-anim-button",
            )),
            None => restyled(el),
        }
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        &mut self.overrides
    }
}

impl IntoElement for Button {
    type Element = gpui::Stateful<gpui::Div>;

    fn into_element(self) -> Self::Element {
        self.build()
    }
}

use gpui::Refineable;
use gpui::prelude::FluentBuilder;

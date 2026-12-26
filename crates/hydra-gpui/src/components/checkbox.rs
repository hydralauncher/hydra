//! components/checkbox-field: a 20px box (radius 4, 1px border, white .5 on
//! hover) that fills white when checked; the check fades and grows from
//! 0.65 to 1 (0.2s ease). The label sits 8px to the right, 20px lines.
//!
//! The keyboard: the field is a tab stop (its hidden `<input>`) and Space
//! toggles it; Enter doesn't, as on a checkbox. No ring shows: the box's
//! `:focus-visible` outline uses `var(--color-primary)`, which Hydra never
//! defines, so the declaration drops to no outline (the input itself is
//! transparent).

use gpui::{
    Div, ElementId, InteractiveElement, MotionDurationExt, ParentElement, SharedString, Stateful,
    Styled, div, millis, px, svg,
};

use crate::assets::icon;
use crate::theme::{self, ease, hex, white};

/// A checkbox with `label`; the check animates itself (element
/// transitions). The caller adds `on_click`.
pub fn checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    checkbox_colored(id, checked, label, disabled, hex(theme::BODY))
}

/// [`checkbox`] with its box as `slots`.
pub fn checkbox_in(
    slots: BoxSlots,
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    checkbox_field(slots, id, checked, label, disabled, hex(theme::BODY))
}

const BOX_SIZE: f32 = 20.0;
const CHECK_SIZE: f32 = 14.0;
const LABEL_X: f32 = BOX_SIZE + 8.0;

pub fn checkbox_in_list(
    slots: BoxSlots,
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    moving: bool,
) -> Stateful<Div> {
    use crate::custom_theme::{has_styles, slot};
    let themed = || {
        [
            slots.normal,
            slots.checked,
            slot::CHECKBOX_LABEL,
            slot::CHECKBOX_CHECKED_ICON,
        ]
        .into_iter()
        .any(has_styles)
    };
    if !moving || themed() {
        return checkbox_in(slots, id, checked, label, false);
    }
    let label: SharedString = label.into();
    field(id.into(), false)
        .h(px(BOX_SIZE))
        .child(painted(checked, label).size_full())
}

fn painted(checked: bool, label: SharedString) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let square = gpui::Bounds::new(bounds.origin, gpui::size(px(BOX_SIZE), px(BOX_SIZE)));
            let (fill, edge) = if checked {
                (hex(0xffffff), hex(0xffffff))
            } else {
                (hex(theme::DARK_BACKGROUND), theme::border())
            };
            let corners = crate::geom::radii(4.);
            window.paint_quad(
                gpui::PaintQuad::new(square)
                    .background(fill)
                    .border_color(theme::with_alpha(fill, 0.0))
                    .corner_radii(corners),
            );
            window.paint_quad(
                gpui::PaintQuad::new(square)
                    .background(theme::with_alpha(edge, 0.0))
                    .border_widths(gpui::Edges::all(px(1.)))
                    .border_color(edge)
                    .corner_radii(corners),
            );
            if checked {
                let inset = px((BOX_SIZE - CHECK_SIZE) / 2.0);
                let check = gpui::Bounds::new(
                    square.origin + gpui::point(inset, inset),
                    gpui::size(px(CHECK_SIZE), px(CHECK_SIZE)),
                );
                let _ = window.paint_svg(
                    check,
                    icon("check"),
                    None,
                    gpui::TransformationMatrix::unit(),
                    theme::hsla(hex(theme::DARK_BACKGROUND)),
                    cx,
                );
            }
            let mut style = window.text_style();
            style.color = theme::hsla(hex(theme::BODY));
            let run = style.to_run(label.len());
            let line = window
                .text_system()
                .shape_line(label, px(theme::BODY_SIZE), &[run]);
            let _ = line.paint(
                square.origin + gpui::point(px(LABEL_X), px(0.)),
                px(BOX_SIZE),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            );
        },
    )
}

/// `checkbox` with the label in `label_color` (CheckboxField's label-color).
pub fn checkbox_colored(
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    disabled: bool,
    label_color: gpui::Rgba,
) -> Stateful<Div> {
    checkbox_field(BoxSlots::DEFAULT, id, checked, label, disabled, label_color)
}

fn checkbox_field(
    slots: BoxSlots,
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    disabled: bool,
    label_color: gpui::Rgba,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let id: ElementId = id.into();
    // CheckboxField: the whole field's hover lights the box
    let group = SharedString::from(format!("checkbox-{id}"));
    field(id, disabled)
        .group(group.clone())
        .flex()
        .items_start()
        .gap(px(8.))
        .child(check_box_in(slots, checked, disabled, group))
        // an empty label: the box alone
        .when(!label.is_empty(), |d| {
            d.child(
                div()
                    .min_w_0()
                    .text_size(px(theme::BODY_SIZE))
                    .line_height(px(20.))
                    .text_color(label_color)
                    // label.checkbox-field__label
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            crate::custom_theme::slot::CHECKBOX_LABEL,
                        )
                    })
                    .child(label),
            )
        })
}

fn field(id: ElementId, disabled: bool) -> Stateful<Div> {
    div()
        .id(id)
        .when(disabled, |d| {
            d.opacity(theme::DISABLED_OPACITY)
                .cursor(gpui::CursorStyle::OperationNotAllowed)
        })
        .when(!disabled, |d| {
            d.cursor_pointer()
                .tab_index(0)
                // Enter on a checkbox doesn't toggle it (GPUI's keyboard
                // click takes Enter and Space)
                .capture_key_down(|ev, window, _| {
                    if ev.keystroke.key == "enter" {
                        window.prevent_default();
                    }
                })
        })
}

/// The box of an indeterminate field (checkbox-field__checkbox--indeterminate):
/// filled white with an 8x2 dark bar instead of the check.
pub fn check_box_indeterminate() -> Stateful<Div> {
    div()
        .id("box")
        .size(px(20.))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(hex(0xffffff))
        .bg(hex(0xffffff))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(8.))
                .h(px(2.))
                .rounded_full()
                .bg(hex(theme::DARK_BACKGROUND)),
        )
}

/// The theme slots of a checkbox's box: unchecked and checked (the
/// settings' and dialogs' generic ones, or a page's own, as the catalogue
/// filters' `.catalogue__filters-sections .checkbox-field__checkbox`).
#[derive(Clone, Copy)]
pub struct BoxSlots {
    pub normal: &'static str,
    pub checked: &'static str,
}

impl BoxSlots {
    pub const DEFAULT: BoxSlots = BoxSlots {
        normal: crate::custom_theme::slot::CHECKBOX,
        checked: crate::custom_theme::slot::CHECKBOX_CHECKED,
    };
    pub const FILTER: BoxSlots = BoxSlots {
        normal: crate::custom_theme::slot::FILTER_CHECKBOX,
        checked: crate::custom_theme::slot::FILTER_CHECKBOX_CHECKED,
    };
}

/// The 20px box alone, lit while `group` (its field) is hovered.
pub fn check_box(checked: bool, disabled: bool, group: SharedString) -> Stateful<Div> {
    check_box_in(BoxSlots::DEFAULT, checked, disabled, group)
}

/// [`check_box`] as `slots`.
pub fn check_box_in(
    slots: BoxSlots,
    checked: bool,
    disabled: bool,
    group: SharedString,
) -> Stateful<Div> {
    let t = if checked { 1.0 } else { 0.0 };
    let box_slot = if checked { slots.checked } else { slots.normal };
    let scale = 0.65 + 0.35 * t;
    div()
        .id("box")
        .size(px(20.))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(if checked {
            hex(0xffffff)
        } else {
            theme::border()
        })
        .bg(if checked {
            hex(0xffffff)
        } else {
            hex(theme::DARK_BACKGROUND)
        })
        // div.checkbox-field__checkbox {.checked}
        .relative()
        .map(|d| crate::custom_theme::apply::surface(d, box_slot, 4.))
        .map(|d| {
            crate::custom_theme::apply::boxed(
                d,
                box_slot,
                crate::custom_theme::apply::BoxProps::SIZE,
            )
        })
        .transitions(move |t| {
            crate::custom_theme::apply::eased(
                t.bg(millis(200).with_easing(ease))
                    .border_color(millis(200).with_easing(ease)),
                box_slot,
            )
        })
        .when(!checked && !disabled, |d| {
            d.group_hover(group, |s| s.border_color(white(0.5)))
        })
        .flex()
        .items_center()
        .justify_center()
        .child(
            // the 14px check grows from 0.65
            svg()
                .path(icon("check"))
                .id("check")
                .size(px(14. * scale))
                .text_color(theme::with_alpha(
                    crate::custom_theme::apply::icon_color(
                        crate::custom_theme::slot::CHECKBOX_CHECKED_ICON,
                    )
                    .or_else(|| crate::custom_theme::apply::icon_color(slots.checked))
                    .unwrap_or(hex(theme::DARK_BACKGROUND)),
                    t,
                ))
                .transitions(|tr| {
                    tr.size(millis(200).with_easing(ease))
                        .text_color(millis(200).with_easing(ease))
                }),
        )
}

use gpui::prelude::FluentBuilder;

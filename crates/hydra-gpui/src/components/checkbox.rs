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
    div()
        .id(id)
        .group(group.clone())
        .flex()
        .items_start()
        .gap(px(8.))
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

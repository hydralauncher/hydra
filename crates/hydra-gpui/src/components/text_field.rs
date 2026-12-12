//! A text field: 40px, radius 8, 1px border that turns white .5 on hover
//! and #dadbe1 while focused (0.2s `ease`), #dadbe1 text at 13.33px, 8px
//! padding. `primary` sits on the dark background, `dark` on the
//! background.

use gpui::{
    AppContext, Div, ElementId, Entity, InteractiveElement, MotionDurationExt, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, millis,
    prelude::FluentBuilder, px,
};
use gpui_elements::editable_text::{EditableTextState, StringStorage, text_input};

use crate::components::input_viewport::input_viewport;
use crate::custom_theme::{apply, slot};
use crate::theme::{self, ease, hex, white};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldTheme {
    Primary,
    Dark,
}

/// A new empty text state for a field.
pub fn text_state<V: 'static>(cx: &mut gpui::Context<V>) -> Entity<EditableTextState> {
    let state = cx.new(|cx| EditableTextState::new(StringStorage::default(), cx));
    // the field joins the tab order
    let handle = gpui::Focusable::focus_handle(state.read(cx), cx);
    crate::components::focus::register_field(state.entity_id(), handle);
    state
}

/// The field around `state`. Listen for `TextChanged` on the state entity.
pub fn text_field(
    id: impl Into<ElementId>,
    state: &Entity<EditableTextState>,
    placeholder: impl Into<SharedString>,
    field_theme: FieldTheme,
) -> Stateful<Div> {
    field(id, state, placeholder, field_theme, None, true, false)
}

/// A password field: GPUI's editor has no mask, so the text is drawn in a
/// monospace face in transparent ink and a run of bullets of the same
/// advance sits over it (the caret and the selection still line up). `len`
/// is the text's char count.
pub fn masked_field(
    id: impl Into<ElementId>,
    state: &Entity<EditableTextState>,
    len: usize,
    placeholder: impl Into<SharedString>,
    field_theme: FieldTheme,
) -> Stateful<Div> {
    field(id, state, placeholder, field_theme, Some(len), true, false)
}

/// The masked field with the show/hide button at its end (the eye icon, the
/// closed eye while the text shows; 16px, muted, 8px padding); `visible`
/// shows the text and `on_toggle` flips it.
pub fn password_field(
    id: impl Into<ElementId>,
    state: &Entity<EditableTextState>,
    len: usize,
    visible: bool,
    placeholder: impl Into<SharedString>,
    field_theme: FieldTheme,
    on_toggle: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let id: ElementId = id.into();
    let toggle_id: SharedString = format!("{id}-toggle-password").into();
    if visible {
        text_field(id, state, placeholder, field_theme)
    } else {
        masked_field(id, state, len, placeholder, field_theme)
    }
    .pr(px(0.))
    .child(
        div()
            .id(toggle_id)
            .flex_none()
            .p(px(8.))
            .cursor_pointer()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| on_toggle(window, cx))
            .child(
                gpui::svg()
                    .path(crate::assets::icon(if visible {
                        "eye-closed-16"
                    } else {
                        "eye-16"
                    }))
                    .size(px(16.))
                    .text_color(hex(theme::MUTED)),
            ),
    )
}

/// Either field: `mask` is the masked text's char count (None: plain
/// text); `enabled: false` takes no edits (the text keeps its color);
/// `error` draws the danger border (hovered or focused too).
pub fn field(
    id: impl Into<ElementId>,
    state: &Entity<EditableTextState>,
    placeholder: impl Into<SharedString>,
    field_theme: FieldTheme,
    mask: Option<usize>,
    enabled: bool,
    error: bool,
) -> Stateful<Div> {
    let (rest, hover, focus) = if error {
        let danger = hex(theme::DANGER);
        (danger, danger, danger)
    } else {
        (theme::border(), white(0.5), hex(0xdadbe1))
    };
    // .text-field-container__text-field--{primary|dark} > input
    // a field that takes no edits is the read-only input
    // (`__text-field-input--read-only`)
    let (field_slot, input_slot) = match (field_theme, enabled) {
        (FieldTheme::Primary, true) => (slot::TEXT_FIELD_PRIMARY, slot::TEXT_FIELD_PRIMARY_INPUT),
        (FieldTheme::Primary, false) => (
            slot::TEXT_FIELD_PRIMARY,
            slot::TEXT_FIELD_PRIMARY_INPUT_READ_ONLY,
        ),
        (FieldTheme::Dark, true) => (slot::TEXT_FIELD_DARK, slot::TEXT_FIELD_DARK_INPUT),
        (FieldTheme::Dark, false) => (slot::TEXT_FIELD_DARK, slot::TEXT_FIELD_DARK_INPUT_READ_ONLY),
    };
    let input_color = apply::text_color(input_slot)
        .or_else(|| apply::text_color(field_slot))
        .unwrap_or(hex(0xdadbe1));
    let placeholder_color =
        apply::pseudo_color(input_slot, hydra_theme::PseudoElement::Placeholder)
            .unwrap_or(hex(0x757575));
    let id: ElementId = id.into();
    let input_id: SharedString = format!("{id}-input").into();
    let input = text_input(input_id)
        .state(state.downgrade())
        .accepts_input(enabled)
        .placeholder(placeholder.into())
        .placeholder_color(placeholder_color)
        .caret_color(theme::hsla(input_color))
        .caret_w(px(1.))
        .flex_1()
        .min_w_0()
        .text_size(px(theme::BUTTON_SIZE))
        .whitespace_nowrap();
    // ::selection
    let input = match apply::selection(input_slot) {
        Some(c) => input.selection_color(c),
        None => input,
    };
    let input = match mask {
        Some(len) => input_viewport(
            input.font_family(theme::monospace()).text_color(white(0.0)),
            state,
        )
        .password_mask(
            len,
            theme::monospace().into(),
            px(theme::BUTTON_SIZE),
            theme::hsla(input_color),
        ),
        None => input_viewport(input.text_color(input_color), state),
    };
    div()
        .id(id)
        .w_full()
        .min_w_0()
        .h(px(40.))
        .flex_shrink(1.)
        .rounded(px(8.))
        .border_1()
        .border_color(rest)
        .bg(hex(match field_theme {
            FieldTheme::Primary => theme::DARK_BACKGROUND,
            FieldTheme::Dark => theme::BACKGROUND,
        }))
        .map(|d| apply::surface(d, field_slot, 8.))
        .map(|d| apply::boxed(d, field_slot, apply::BoxProps::INNER_HEIGHT))
        .map(|mut d| {
            let style = d.style();
            if style.min_size.height.is_none() && style.max_size.height.is_none() {
                style.min_size.height = style.size.height;
            }
            d
        })
        .transitions(|t| {
            crate::custom_theme::apply::eased(
                t.border_color(millis(200).with_easing(ease)),
                field_slot,
            )
        })
        .hover(move |s| apply::hover(s.border_color(hover), field_slot))
        .focus(move |s| apply::focus(s.border_color(focus), field_slot))
        .flex()
        .items_center()
        .px(px(8.))
        .overflow_hidden()
        // a tab stop (Tab focuses the field; its border turns #dadbe1)
        .when_some(
            crate::components::focus::field_handle(state.entity_id()),
            |d, handle| d.track_focus(&handle),
        )
        .child(input)
}

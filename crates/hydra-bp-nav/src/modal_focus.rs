//! The Tab order inside a modal: [`trap_modal_tab_focus`] picks the control
//! Tab or Shift+Tab moves to, cycling through the modal's controls.
//!
//! The caller describes the dialog's focusable elements as
//! [`ModalFocusCandidate`] values, in tree order.

/// One focusable element of the dialog: an active focus item, or a button,
/// link, input (not a hidden one), select, textarea or other element with a
/// tab index, unless its tab index is `-1`.
///
/// Focus items use a roving tab index, so active focus items are included
/// even when their native tab index is `-1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModalFocusCandidate {
    /// The element or an ancestor is hidden, inert or disabled, or is a
    /// disabled or hidden focus item.
    pub is_hidden_or_disabled_by_ancestor: bool,
    /// The element itself is disabled.
    pub is_disabled: bool,
    /// A strict ancestor is an active focus item.
    pub is_inside_active_focus_item: bool,
    /// The element is an `input`, `select` or `textarea`.
    pub is_editable: bool,
    /// The element is rendered.
    pub has_client_rects: bool,
    /// The element is laid out but invisible.
    pub is_visibility_hidden: bool,
    /// The element has the focus or contains the focused element.
    pub has_focus: bool,
}

/// Where Tab moves the focus to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalTabTarget {
    /// The candidate at this index of the input slice.
    Candidate(usize),
    /// No focusable control: the dialog itself takes the focus.
    Dialog,
}

/// The control Tab (or Shift+Tab) moves to inside a modal, cycling through
/// its controls.
///
/// `candidates` are the dialog's focusable elements, in tree order;
/// `contains(a, b)` tells whether `candidates[a]` contains `candidates[b]`
/// (true for `a == b`).
///
/// Rules:
///
/// * hidden, disabled and unrendered candidates are dropped, as are
///   non-editable elements nested inside an active focus item (the focus
///   item stands for them);
/// * a candidate that contains another candidate's native field
///   (`input`/`select`/`textarea`) is dropped: the field replaces its
///   controller wrapper in the Tab sequence;
/// * when no remaining control has the focus, Tab enters at the first one
///   and Shift+Tab at the last; otherwise the focus moves by one, wrapping.
///
/// Around it, the caller stops the key event, switches to gamepad mode and
/// clears the pending gamepad focus, calls `set_focus` on the closest active
/// focus item of the returned control, then moves native focus to it as a
/// physical-keyboard focus.
pub fn trap_modal_tab_focus(
    candidates: &[ModalFocusCandidate],
    contains: impl Fn(usize, usize) -> bool,
    shift_key: bool,
) -> ModalTabTarget {
    let visible: Vec<usize> = candidates
        .iter()
        .enumerate()
        .filter(|(_, element)| {
            if element.is_hidden_or_disabled_by_ancestor
                || element.is_disabled
                || (element.is_inside_active_focus_item && !element.is_editable)
                || !element.has_client_rects
            {
                return false;
            }

            !element.is_visibility_hidden
        })
        .map(|(index, _)| index)
        .collect();

    // Native fields replace their controller wrapper in the Tab sequence.
    let editable_controls: Vec<usize> = visible
        .iter()
        .copied()
        .filter(|index| candidates[*index].is_editable)
        .collect();
    let controls: Vec<usize> = visible
        .iter()
        .copied()
        .filter(|element| {
            !editable_controls
                .iter()
                .any(|control| control != element && contains(*element, *control))
        })
        .collect();

    let to_target = |position: usize| {
        controls
            .get(position)
            .map(|index| ModalTabTarget::Candidate(*index))
            .unwrap_or(ModalTabTarget::Dialog)
    };

    let Some(focused_index) = controls
        .iter()
        .position(|index| candidates[*index].has_focus)
    else {
        if controls.is_empty() {
            return ModalTabTarget::Dialog;
        }

        return to_target(if shift_key { controls.len() - 1 } else { 0 });
    };

    let next_index = if shift_key {
        (focused_index + controls.len() - 1) % controls.len()
    } else {
        (focused_index + 1) % controls.len()
    };

    to_target(next_index)
}

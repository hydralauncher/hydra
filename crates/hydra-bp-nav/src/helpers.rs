//! Small helpers: item focus targets, row grouping, the physical-keyboard
//! focus bookkeeping, the gamepad repeat timing and the keyboard mapping.

use crate::js_sort::js_sort_by;
use crate::service::{FocusDirection, FocusOverrideTarget};

// --- Item focus targets ---------------------------------------------------

/// An override target that focuses the item.
pub fn get_item_focus_target(item_id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(item_id)
}

/// [`get_item_focus_target`], or `None` for a missing or empty id.
pub fn get_optional_item_focus_target(item_id: Option<&str>) -> Option<FocusOverrideTarget> {
    match item_id {
        Some(item_id) if !item_id.is_empty() => Some(get_item_focus_target(item_id)),
        _ => None,
    }
}

// --- Rows -----------------------------------------------------------------

/// Items whose tops are at most this many pixels apart share a row.
pub const ROW_TOLERANCE_PX: f64 = 24.0;

/// Sorts items top-to-bottom then left-to-right (tops within
/// [`ROW_TOLERANCE_PX`] count as the same row) and splits them into rows,
/// each sorted by `left`. A row is compared against the `top` of its first
/// item.
pub fn group_items_into_rows<T>(
    items: Vec<T>,
    top: impl Fn(&T) -> f64,
    left: impl Fn(&T) -> f64,
) -> Vec<Vec<T>> {
    let mut sorted_items = items;

    js_sort_by(&mut sorted_items, |a, b| {
        if (top(a) - top(b)).abs() > ROW_TOLERANCE_PX {
            return top(a) - top(b);
        }

        left(a) - left(b)
    });

    let mut rows: Vec<Vec<T>> = Vec::new();

    for item in sorted_items {
        let starts_new_row = match rows.last() {
            None => true,
            Some(last_row) => (top(&last_row[0]) - top(&item)).abs() > ROW_TOLERANCE_PX,
        };

        if starts_new_row {
            rows.push(vec![item]);
            continue;
        }

        if let Some(last_row) = rows.last_mut() {
            last_row.push(item);
            js_sort_by(last_row, |left_item, right_item| {
                left(left_item) - left(right_item)
            });
        }
    }

    rows
}

/// The item whose centre is nearest to `center_x`; the earliest one wins a
/// tie.
pub fn get_closest_item_by_center_x<T>(
    items: &[T],
    center_x: f64,
    item_center_x: impl Fn(&T) -> f64,
) -> Option<&T> {
    if items.is_empty() {
        return None;
    }

    let mut sorted: Vec<&T> = items.iter().collect();

    js_sort_by(&mut sorted, |a, b| {
        (item_center_x(a) - center_x).abs() - (item_center_x(b) - center_x).abs()
    });

    sorted.into_iter().next()
}

// --- Physical keyboard focus ----------------------------------------------

/// The targets the physical keyboard is focusing right now, keyed by an
/// element id of the caller's choosing.
///
/// Focus handlers that run while native focus moves see
/// [`Self::is_physical_keyboard_focus`] return `true` for the target. The
/// UI wraps the move as
/// `let token = set.begin(id); /* move native focus */ set.end(token);`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhysicalKeyboardFocusTargets {
    targets: Vec<String>,
}

/// Returned by [`PhysicalKeyboardFocusTargets::begin`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "pass the token to PhysicalKeyboardFocusTargets::end"]
pub struct PhysicalKeyboardFocusToken {
    target: String,
    already_suppressed: bool,
}

impl PhysicalKeyboardFocusTargets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the physical keyboard is focusing the target.
    pub fn is_physical_keyboard_focus(&self, target: &str) -> bool {
        self.targets.iter().any(|candidate| candidate == target)
    }

    /// Marks the target, before native focus moves to it.
    pub fn begin(&mut self, target: &str) -> PhysicalKeyboardFocusToken {
        let already_suppressed = self.is_physical_keyboard_focus(target);

        if !already_suppressed {
            self.targets.push(target.to_string());
        }

        PhysicalKeyboardFocusToken {
            target: target.to_string(),
            already_suppressed,
        }
    }

    /// Unmarks the target once native focus moved, unless an outer call had
    /// already marked it.
    pub fn end(&mut self, token: PhysicalKeyboardFocusToken) {
        if !token.already_suppressed {
            self.targets.retain(|candidate| *candidate != token.target);
        }
    }
}

// --- Gamepad repeat -------------------------------------------------------

/// How long a held direction waits before it repeats (milliseconds).
pub const GAMEPAD_REPEAT_INITIAL_DELAY: u64 = 400;

/// The interval between repeats of a held direction (milliseconds).
pub const GAMEPAD_REPEAT_INTERVAL: u64 = 81;

/// Held directions repeat at one steady rate.
pub fn get_gamepad_repeat_interval() -> u64 {
    GAMEPAD_REPEAT_INTERVAL
}

// --- Input ----------------------------------------------------------------

/// How long a button stays down before its hold action fires
/// (milliseconds).
pub const HOLD_THRESHOLD_MS: u64 = 400;

/// Arrows and WASD (case-insensitive). `key` is a key name such as
/// `ArrowUp` or `w`.
pub fn resolve_keyboard_direction(key: &str) -> Option<FocusDirection> {
    let lower = key.to_lowercase();

    if key == "ArrowUp" || lower == "w" {
        return Some(FocusDirection::Up);
    }

    if key == "ArrowDown" || lower == "s" {
        return Some(FocusDirection::Down);
    }

    if key == "ArrowLeft" || lower == "a" {
        return Some(FocusDirection::Left);
    }

    if key == "ArrowRight" || lower == "d" {
        return Some(FocusDirection::Right);
    }

    None
}

/// Whether `key` triggers the primary action: `Enter`, `" "` or
/// `Spacebar`.
pub fn is_primary_key(key: &str) -> bool {
    key == "Enter" || key == " " || key.to_lowercase() == "spacebar"
}

//! The input mode, gamepad or mouse, and the focus snapshots that let a
//! mode switch restore the focus.
//!
//! The state machine has two modes. Gamepad (also keyboard) mode shows the
//! focus ring and hides the cursor; mouse mode clears the navigation focus.
//! Timestamps are milliseconds, passed in by the caller.
//!
//! The caller hides the cursor and disables pointer events in gamepad mode
//! when a method here reports a mode change. It also finds the focus item
//! under the pointer.

use crate::layout::{
    BIG_PICTURE_CONTENT_REGION_ID, get_big_picture_content_entry_region_id_from_pathname,
};
use crate::service::{FocusDirection, NavigationService, SetFocusRegionOptions};

/// The active input mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum InputMode {
    #[default]
    Gamepad,
    Mouse,
}

/// A focus id and when it was recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct FocusSnapshot {
    pub focus_id: String,
    pub captured_at: f64,
}

/// A mouse-hovered item is restored as the gamepad focus only if the hover
/// is at most this old.
pub const MOUSE_FOCUS_RESTORE_WINDOW_MS: f64 = 1000.0;

/// Pointer activity switches to mouse mode only from gamepad mode and only
/// when the gamepad was not just used (stick drift and controller-driven
/// cursor motion must not flip the mode).
pub fn should_enter_mouse_mode(mode: InputMode, has_recent_gamepad_activity: bool) -> bool {
    mode == InputMode::Gamepad && !has_recent_gamepad_activity
}

/// The input mode and its focus snapshots.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InputModeStore {
    mode: InputMode,
    mouse_focus_snapshot: Option<FocusSnapshot>,
    gamepad_focus_snapshot: Option<FocusSnapshot>,
    pending_gamepad_focus: bool,
}

impl InputModeStore {
    /// The initial state: gamepad mode, no snapshots.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mode(&self) -> InputMode {
        self.mode
    }

    pub fn mouse_focus_snapshot(&self) -> Option<&FocusSnapshot> {
        self.mouse_focus_snapshot.as_ref()
    }

    pub fn gamepad_focus_snapshot(&self) -> Option<&FocusSnapshot> {
        self.gamepad_focus_snapshot.as_ref()
    }

    /// Set when entering gamepad mode restored a focus: the input that
    /// caused the switch must be swallowed instead of acted on.
    pub fn pending_gamepad_focus(&self) -> bool {
        self.pending_gamepad_focus
    }

    /// Enters gamepad mode. No-op (returns `false`) when already in gamepad
    /// mode. Otherwise restores the focus, preferring the item the mouse
    /// last hovered (if hovered within [`MOUSE_FOCUS_RESTORE_WINDOW_MS`])
    /// over the last gamepad-focused item, and returns `true`: the caller
    /// then hides the cursor.
    pub fn set_gamepad_mode(&mut self, now: f64, navigation: &mut NavigationService) -> bool {
        if self.mode == InputMode::Gamepad {
            return false;
        }

        let mut restored_focus_id: Option<String> = None;

        if let Some(snapshot) = self.mouse_focus_snapshot.as_ref()
            && now - snapshot.captured_at <= MOUSE_FOCUS_RESTORE_WINDOW_MS
            && navigation.node(&snapshot.focus_id).is_some()
        {
            restored_focus_id = navigation.set_focus(&snapshot.focus_id);
        }

        if restored_focus_id.is_none()
            && let Some(gamepad_snapshot) = self.gamepad_focus_snapshot.as_ref()
            && navigation.node(&gamepad_snapshot.focus_id).is_some()
        {
            restored_focus_id = navigation.set_focus(&gamepad_snapshot.focus_id);
        }

        self.mode = InputMode::Gamepad;
        self.mouse_focus_snapshot = None;
        self.pending_gamepad_focus = restored_focus_id.is_some();
        true
    }

    /// Enters mouse mode. Returns whether the mode changed; on `true` the
    /// caller shows the cursor again and runs
    /// [`InputModeStore::on_mode_changed`].
    pub fn set_mouse_mode(&mut self) -> bool {
        if self.mode == InputMode::Mouse {
            return false;
        }

        self.mode = InputMode::Mouse;
        true
    }

    /// Records the hovered item; `None` or an empty id clears it.
    pub fn set_mouse_focus_snapshot(&mut self, focus_id: Option<&str>, now: f64) {
        self.mouse_focus_snapshot = to_snapshot(focus_id, now);
    }

    /// Records the gamepad-focused item; `None` or an empty id clears it.
    pub fn set_gamepad_focus_snapshot(&mut self, focus_id: Option<&str>, now: f64) {
        self.gamepad_focus_snapshot = to_snapshot(focus_id, now);
    }

    /// Clears [`Self::pending_gamepad_focus`].
    pub fn clear_pending_gamepad_focus(&mut self) {
        self.pending_gamepad_focus = false;
    }

    // --- Event handling ---------------------------------------------------

    /// Call when the mode or the current focus id changed. In gamepad mode it
    /// records the focused node as the gamepad snapshot.
    pub fn track_gamepad_focus(&mut self, navigation: &NavigationService, now: f64) {
        if self.mode != InputMode::Gamepad {
            return;
        }

        let Some(current_focus_id) = navigation.current_focus_id() else {
            return;
        };

        if navigation.node(current_focus_id).is_none() {
            return;
        }

        self.set_gamepad_focus_snapshot(Some(current_focus_id), now);
    }

    /// Call on mouse move, mouse down, wheel and context menu.
    /// `target_focus_id` is the focus item under the pointer, if any. Returns
    /// whether mouse mode was entered; the caller then also cancels a context
    /// menu event.
    pub fn on_pointer_activity(
        &mut self,
        target_focus_id: Option<&str>,
        has_recent_gamepad_activity: bool,
        now: f64,
    ) -> bool {
        if !should_enter_mouse_mode(self.mode, has_recent_gamepad_activity) {
            return false;
        }

        self.set_mouse_focus_snapshot(target_focus_id, now);
        self.set_mouse_mode()
    }

    /// Call on mouse over. In mouse mode it keeps the mouse snapshot on the
    /// hovered focus item (cleared when the pointer is over something that
    /// is not a registered node).
    pub fn on_mouse_over(
        &mut self,
        target_focus_id: Option<&str>,
        navigation: &NavigationService,
        now: f64,
    ) {
        if self.mode != InputMode::Mouse {
            return;
        }

        let current_snapshot_id = self
            .mouse_focus_snapshot
            .as_ref()
            .map(|snapshot| snapshot.focus_id.as_str());

        if target_focus_id == current_snapshot_id {
            return;
        }

        if let Some(focus_id) = target_focus_id
            && !focus_id.is_empty()
            && navigation.node(focus_id).is_some()
        {
            self.set_mouse_focus_snapshot(Some(focus_id), now);
            return;
        }

        self.set_mouse_focus_snapshot(None, now);
    }

    /// Call with the previous mode after every mode change. On gamepad ->
    /// mouse it clears the navigation focus and returns `true`; the caller
    /// then also blurs the natively focused element and closes the virtual
    /// keyboard without restoring focus.
    pub fn on_mode_changed(
        &self,
        previous_mode: InputMode,
        navigation: &mut NavigationService,
    ) -> bool {
        if previous_mode != InputMode::Gamepad || self.mode != InputMode::Mouse {
            return false;
        }

        navigation.clear_focus();
        true
    }

    // --- Input recovery ---------------------------------------------------

    /// Run before every direction and button input. Switches to gamepad mode;
    /// returns `true` when the input must be swallowed because it only served
    /// to bring the focus back (either the mode switch restored a focus, or
    /// there was no focus and the page's entry region just received it).
    ///
    /// `mode_changed` reports whether gamepad mode was entered by this call
    /// (so the caller can hide the cursor).
    pub fn recover_gamepad_focus_or_fallback(
        &mut self,
        pathname: &str,
        now: f64,
        navigation: &mut NavigationService,
    ) -> GamepadFocusRecovery {
        let mode_changed = self.set_gamepad_mode(now, navigation);

        if self.pending_gamepad_focus {
            self.clear_pending_gamepad_focus();

            return GamepadFocusRecovery {
                swallow_input: true,
                mode_changed,
            };
        }

        if navigation.current_focus_id().is_some() {
            return GamepadFocusRecovery {
                swallow_input: false,
                mode_changed,
            };
        }

        let content_region_id = get_big_picture_content_entry_region_id_from_pathname(pathname)
            .unwrap_or(BIG_PICTURE_CONTENT_REGION_ID);
        let focused = navigation.set_focus_region(
            content_region_id,
            FocusDirection::Right,
            &SetFocusRegionOptions {
                initial_focus_id: None,
                prefer_remembered_focus: Some(false),
            },
        );

        GamepadFocusRecovery {
            swallow_input: focused.is_some(),
            mode_changed,
        }
    }
}

/// Result of [`InputModeStore::recover_gamepad_focus_or_fallback`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GamepadFocusRecovery {
    /// `true` means "do not process this input".
    pub swallow_input: bool,
    /// Gamepad mode was entered by this call.
    pub mode_changed: bool,
}

fn to_snapshot(focus_id: Option<&str>, now: f64) -> Option<FocusSnapshot> {
    match focus_id {
        Some(focus_id) if !focus_id.is_empty() => Some(FocusSnapshot {
            focus_id: focus_id.to_string(),
            captured_at: now,
        }),
        _ => None,
    }
}

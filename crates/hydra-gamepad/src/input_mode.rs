//! Whether Big Picture is driven by the controller (no cursor, no pointer
//! events) or by the mouse, and which item gets the focus back when the
//! controller takes over.
//!
//! Big Picture wires it like this:
//! - any controller button press (accepted or not): [`InputModeState::set_gamepad_mode`];
//! - mouse move / down / wheel / context menu, when
//!   [`should_enter_mouse_mode`] says so: remember the navigation item under
//!   the pointer ([`InputModeState::set_mouse_focus_snapshot`]), then
//!   [`InputModeState::set_mouse_mode`]; going from gamepad to mouse also
//!   blurs the focused element, clears the navigation focus and closes the
//!   virtual keyboard without restoring focus;
//! - while in mouse mode, hovering a navigation item updates the mouse
//!   snapshot; while in gamepad mode, every focus change updates the gamepad
//!   snapshot.

/// What drives Big Picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Gamepad,
    Mouse,
}

impl InputMode {
    /// The mode's name: `gamepad` or `mouse`.
    pub fn as_str(self) -> &'static str {
        match self {
            InputMode::Gamepad => "gamepad",
            InputMode::Mouse => "mouse",
        }
    }
}

/// An item hovered at most this long ago is where the controller starts
/// from.
pub const MOUSE_FOCUS_RESTORE_WINDOW_MS: u64 = 1000;

/// A navigation item and when it was hovered or focused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusSnapshot {
    pub focus_id: String,
    pub captured_at: u64,
}

/// Pointer activity only takes over when no controller input was accepted
/// in the last 350 ms (`GamepadService::was_gamepad_recently_active`).
pub fn should_enter_mouse_mode(mode: InputMode, has_recent_gamepad_activity: bool) -> bool {
    mode == InputMode::Gamepad && !has_recent_gamepad_activity
}

/// The input mode and its focus snapshots. Big Picture starts in gamepad
/// mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputModeState {
    pub mode: InputMode,
    pub mouse_focus_snapshot: Option<FocusSnapshot>,
    pub gamepad_focus_snapshot: Option<FocusSnapshot>,
    /// Set when entering gamepad mode restored a focus: the input that
    /// caused the switch is spent on it.
    pub pending_gamepad_focus: bool,
}

impl Default for InputModeState {
    fn default() -> Self {
        Self {
            mode: InputMode::Gamepad,
            mouse_focus_snapshot: None,
            gamepad_focus_snapshot: None,
            pending_gamepad_focus: false,
        }
    }
}

impl InputModeState {
    /// Switches to gamepad mode. `try_focus(id)` focuses a navigation item:
    /// true when the item exists and took the focus. The item hovered
    /// within the last second is tried first, then the last item the
    /// controller focused. Returns false when the mode already was gamepad
    /// (nothing happens).
    pub fn set_gamepad_mode(&mut self, now: u64, mut try_focus: impl FnMut(&str) -> bool) -> bool {
        if self.mode == InputMode::Gamepad {
            return false;
        }

        let mut restored = false;

        if let Some(snapshot) = &self.mouse_focus_snapshot {
            if now.saturating_sub(snapshot.captured_at) <= MOUSE_FOCUS_RESTORE_WINDOW_MS {
                restored = try_focus(&snapshot.focus_id);
            }
        }

        if !restored {
            if let Some(snapshot) = &self.gamepad_focus_snapshot {
                restored = try_focus(&snapshot.focus_id);
            }
        }

        self.mode = InputMode::Gamepad;
        self.mouse_focus_snapshot = None;
        self.pending_gamepad_focus = restored;
        true
    }

    /// Switches to mouse mode. Returns false when the mode already was mouse.
    pub fn set_mouse_mode(&mut self) -> bool {
        if self.mode == InputMode::Mouse {
            return false;
        }
        self.mode = InputMode::Mouse;
        true
    }

    /// Remembers the item under the pointer.
    pub fn set_mouse_focus_snapshot(&mut self, focus_id: Option<&str>, now: u64) {
        self.mouse_focus_snapshot = focus_id.map(|id| FocusSnapshot {
            focus_id: id.to_owned(),
            captured_at: now,
        });
    }

    /// Remembers the item the controller focused.
    pub fn set_gamepad_focus_snapshot(&mut self, focus_id: Option<&str>, now: u64) {
        self.gamepad_focus_snapshot = focus_id.map(|id| FocusSnapshot {
            focus_id: id.to_owned(),
            captured_at: now,
        });
    }

    /// Clears [`InputModeState::pending_gamepad_focus`].
    pub fn clear_pending_gamepad_focus(&mut self) {
        self.pending_gamepad_focus = false;
    }
}

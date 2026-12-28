//! The adapter from the gamepad service to the shell's navigation input
//! (`big_picture::nav::input::NavInput` in `hydra-gpui`).
//!
//! [`NavInput`] mirrors the shell's enum: the same variants with the same
//! fields (`Direction(_)`, `Button { button, pressed }`,
//! `StickMove { stick, direction }`, `ButtonRepeat(_)`,
//! `ActiveGamepadChanged`, `AnyButtonPress`), over this crate's [`Button`],
//! [`StickSide`] and [`Direction`] (same variants, same order as the
//! shell's `PadButton`, `Stick` and `hydra_bp_nav::FocusDirection`).
//!
//! - [`NavInput::ButtonRepeat`]: every button press listener runs again on
//!   the repeats of a held D-pad direction or bumper (400 ms, then every
//!   81 ms), so tabs, the settings sections and the viewers keep stepping
//!   while LB / RB is held. A pressed / released edge cannot carry that.
//! - [`NavInput::AnyButtonPress`]: switches to gamepad mode. It fires for
//!   every button press the service sees while input is on: of any
//!   controller, accepted or not (a second pad inside the 250 ms switch
//!   window, an echo), and on every repeat. Never while input is off, never
//!   for a stick.
//!
//! [`NavInputStream`] produces them from the hub's samples, from the active
//! controller's accepted events only (but for `AnyButtonPress`), in the
//! order given at [`NavInputStream::pump_with`].
//! [`nav_input_adapter!`](crate::nav_input_adapter) writes the conversion
//! into the shell's own enum.

use std::collections::BTreeSet;

use crate::backend::layout_platform;
use crate::hub::GamepadHub;
use crate::layout::Platform;
use crate::raw::Gamepads;
use crate::service::GamepadService;
use crate::types::{Button, Direction, GamepadEvent, StickSide};

/// One input for the navigation, mirroring the shell's `NavInput`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavInput {
    /// The D-pad or the left stick of the active controller asks for a
    /// move: when pressed or pushed past the threshold, then on every
    /// repeat.
    Direction(Direction),
    /// A button of the active controller went down or up. Also sent while
    /// input is off (the navigation remembers which buttons went down then
    /// and ignores them until released). When another controller takes
    /// over, a button held on both the old and the new one sends no edge
    /// (see [`NavInput::ActiveGamepadChanged`]).
    Button { button: Button, pressed: bool },
    /// A stick of the active controller entered a direction, or a repeat of
    /// it. The left stick also sends [`NavInput::Direction`]; pages listen
    /// to the right one to scroll.
    StickMove {
        stick: StickSide,
        direction: Direction,
    },
    /// The active controller changed (another controller took over, or the
    /// active one left). Sent before the `Button` edges of the same sample,
    /// so the hold sessions are reset before the hold effect runs.
    ActiveGamepadChanged,
    /// A held D-pad direction or bumper of the active controller repeated:
    /// that button's press listeners run again (the shell's
    /// `ButtonRepeat(PadButton)`). A D-pad repeat also sends its
    /// `Direction`.
    ButtonRepeat(Button),
    /// Any button press: switches to gamepad mode. See the module
    /// documentation for when it fires.
    AnyButtonPress,
}

/// The service plus the active controller and buttons it last reported.
pub struct NavInputStream {
    pub service: GamepadService,
    last_active: Option<usize>,
    /// The active controller's pressed buttons at the last pump (kept
    /// across a change of controller).
    last_pressed: BTreeSet<Button>,
    /// Every service event of the last pump, accepted or not (the
    /// diagnostics overlay shows them all).
    pub last_events: Vec<GamepadEvent>,
    /// For each [`NavInput::Direction`] of the last pump, in order: whether
    /// it repeats a held one.
    pub last_direction_repeats: Vec<bool>,
}

impl Default for NavInputStream {
    fn default() -> Self {
        Self::new()
    }
}

impl NavInputStream {
    /// For the hub's default backends.
    pub fn new() -> Self {
        Self::with_platform(layout_platform())
    }

    pub fn with_platform(platform: Platform) -> Self {
        Self {
            service: GamepadService::new(platform),
            last_active: None,
            last_pressed: BTreeSet::new(),
            last_events: Vec::new(),
            last_direction_repeats: Vec::new(),
        }
    }

    /// Reads the hub's latest sample, runs the repeats due, and asks the
    /// hub to wake the window at the next one. `input_active` says whether
    /// input is active (the window is the focused, visible one and Alt /
    /// Meta is not held); it turns the service's input on or off. Call on
    /// the UI thread when the hub wakes it, and hand each input to the
    /// navigation's `dispatch`.
    pub fn pump(&mut self, hub: &GamepadHub, input_active: bool) -> Vec<NavInput> {
        self.set_input_enabled(input_active);
        let inputs = self.pump_with(&hub.gamepads(), hub.now_ms());
        hub.wake_at(self.service.next_deadline());
        inputs
    }

    /// [`NavInputStream::pump`] on a given sample and time.
    ///
    /// Within one sample the order is: what the service reports while it
    /// polls (for each press: `AnyButtonPress`, then the button's
    /// listeners, so `Direction` and `ButtonRepeat`; for each stick move:
    /// `Direction` for the left stick, then `StickMove`), then the state
    /// changes (`ActiveGamepadChanged`, then the `Button` edges).
    pub fn pump_with(&mut self, gamepads: &Gamepads, now: u64) -> Vec<NavInput> {
        let mut out = Vec::new();

        let events = self.service.poll(gamepads, now);
        self.last_events.clone_from(&events);
        self.last_direction_repeats.clear();
        for event in events {
            match event {
                GamepadEvent::ButtonPress(press) => {
                    // The any-button listeners run first and whatever `meta`
                    // says.
                    out.push(NavInput::AnyButtonPress);
                    if !press.is_active_gamepad_event() {
                        continue;
                    }
                    if let Some(direction) = dpad_direction(press.button) {
                        out.push(NavInput::Direction(direction));
                        self.last_direction_repeats.push(press.repeat);
                    }
                    if press.repeat {
                        out.push(NavInput::ButtonRepeat(press.button));
                    }
                }
                GamepadEvent::StickMove(movement) if movement.is_active_gamepad_event() => {
                    if movement.side == StickSide::Left {
                        out.push(NavInput::Direction(movement.direction));
                        self.last_direction_repeats.push(movement.repeat);
                    }
                    out.push(NavInput::StickMove {
                        stick: movement.side,
                        direction: movement.direction,
                    });
                }
                _ => {}
            }
        }

        // The state changes: the active controller, then the button edges.
        let active = self.service.active_gamepad_index();
        if active != self.last_active {
            self.last_active = active;
            out.push(NavInput::ActiveGamepadChanged);
        }
        let pressed: BTreeSet<Button> = Button::ALL
            .into_iter()
            .filter(|button| self.service.is_active_button_pressed(*button))
            .collect();
        for button in self.last_pressed.difference(&pressed) {
            out.push(NavInput::Button {
                button: *button,
                pressed: false,
            });
        }
        for button in pressed.difference(&self.last_pressed) {
            out.push(NavInput::Button {
                button: *button,
                pressed: true,
            });
        }
        self.last_pressed = pressed;

        out
    }

    /// Turns the service's input on or off. Turning it off drops the
    /// running repeats at once: call it (or [`NavInputStream::pump`]) from
    /// the window's activation and Alt / Meta handlers too, so a blur
    /// shorter than one repeat still stops a held direction.
    pub fn set_input_enabled(&mut self, enabled: bool) {
        self.service.set_input_enabled(enabled);
    }

    /// An input was accepted in the last 350 ms (a press, a stick move or a
    /// repeat; never a release, never while input is off). The mouse takes
    /// over only when this is false.
    pub fn was_gamepad_recently_active(&self, hub: &GamepadHub) -> bool {
        self.service.was_gamepad_recently_active(hub.now_ms())
    }

    /// When the next repeat is due.
    pub fn next_deadline(&self) -> Option<u64> {
        self.service.next_deadline()
    }
}

fn dpad_direction(button: Button) -> Option<Direction> {
    match button {
        Button::DpadUp => Some(Direction::Up),
        Button::DpadDown => Some(Direction::Down),
        Button::DpadLeft => Some(Direction::Left),
        Button::DpadRight => Some(Direction::Right),
        _ => None,
    }
}

/// Writes `impl $nav { pub fn from_pad(input: hydra_gamepad::NavInput) -> Option<Self> }`
/// for the shell's own input enum, matching variants by name. Invoke it next
/// to the enum (in `big_picture/nav/input.rs`), with the shell's names for
/// the enum, its button type, its stick type and the focus direction:
///
/// ```ignore
/// hydra_gamepad::nav_input_adapter!(NavInput, PadButton, Stick, FocusDirection);
/// ```
///
/// That form is for an enum with the first four variants only, and returns
/// `None` for [`NavInput::ButtonRepeat`] and [`NavInput::AnyButtonPress`].
/// For an enum with a `ButtonRepeat(PadButton)` variant, name it, and
/// `AnyButtonPress` stays `None`:
///
/// ```ignore
/// hydra_gamepad::nav_input_adapter!(NavInput, PadButton, Stick, FocusDirection, repeat: ButtonRepeat);
/// ```
///
/// When the enum also has a unit variant for the any-button press (the
/// shell's does), name it too:
///
/// ```ignore
/// hydra_gamepad::nav_input_adapter!(
///     NavInput, PadButton, Stick, FocusDirection,
///     repeat: ButtonRepeat, any_press: AnyButtonPress
/// );
/// ```
#[macro_export]
macro_rules! nav_input_adapter {
    ($nav:ident, $button:ident, $stick:ident, $direction:ident) => {
        $crate::nav_input_adapter!(@impl $nav, $button, $stick, $direction, |_button| None, None);
    };
    (
        $nav:ident, $button:ident, $stick:ident, $direction:ident,
        repeat: $repeat:ident $(,)?
    ) => {
        $crate::nav_input_adapter!(
            @impl $nav, $button, $stick, $direction,
            |button| Some($nav::$repeat(button)),
            None
        );
    };
    (
        $nav:ident, $button:ident, $stick:ident, $direction:ident,
        repeat: $repeat:ident, any_press: $any:ident $(,)?
    ) => {
        $crate::nav_input_adapter!(
            @impl $nav, $button, $stick, $direction,
            |button| Some($nav::$repeat(button)),
            Some($nav::$any)
        );
    };
    (@impl $nav:ident, $button:ident, $stick:ident, $direction:ident, $repeat:expr, $any:expr) => {
        impl $nav {
            /// The gamepad crate's input as this enum
            /// (`hydra_gamepad::nav_input_adapter!`).
            #[allow(clippy::redundant_closure_call)]
            pub fn from_pad(input: $crate::NavInput) -> ::core::option::Option<Self> {
                fn direction(direction: $crate::Direction) -> $direction {
                    match direction {
                        $crate::Direction::Up => $direction::Up,
                        $crate::Direction::Down => $direction::Down,
                        $crate::Direction::Left => $direction::Left,
                        $crate::Direction::Right => $direction::Right,
                    }
                }
                fn button(button: $crate::Button) -> $button {
                    match button {
                        $crate::Button::A => $button::A,
                        $crate::Button::B => $button::B,
                        $crate::Button::X => $button::X,
                        $crate::Button::Y => $button::Y,
                        $crate::Button::LeftBumper => $button::LeftBumper,
                        $crate::Button::RightBumper => $button::RightBumper,
                        $crate::Button::LeftTrigger => $button::LeftTrigger,
                        $crate::Button::RightTrigger => $button::RightTrigger,
                        $crate::Button::DpadUp => $button::DpadUp,
                        $crate::Button::DpadDown => $button::DpadDown,
                        $crate::Button::DpadLeft => $button::DpadLeft,
                        $crate::Button::DpadRight => $button::DpadRight,
                        $crate::Button::LeftStickPress => $button::LeftStickPress,
                        $crate::Button::RightStickPress => $button::RightStickPress,
                        $crate::Button::Back => $button::Back,
                        $crate::Button::Start => $button::Start,
                        $crate::Button::Home => $button::Home,
                        $crate::Button::Trackpad => $button::Trackpad,
                    }
                }
                fn stick(stick: $crate::StickSide) -> $stick {
                    match stick {
                        $crate::StickSide::Left => $stick::Left,
                        $crate::StickSide::Right => $stick::Right,
                    }
                }
                match input {
                    $crate::NavInput::Direction(d) => Some($nav::Direction(direction(d))),
                    $crate::NavInput::Button { button: b, pressed } => Some($nav::Button {
                        button: button(b),
                        pressed,
                    }),
                    $crate::NavInput::StickMove {
                        stick: s,
                        direction: d,
                    } => Some($nav::StickMove {
                        stick: stick(s),
                        direction: direction(d),
                    }),
                    $crate::NavInput::ActiveGamepadChanged => Some($nav::ActiveGamepadChanged),
                    $crate::NavInput::ButtonRepeat(b) => ($repeat)(button(b)),
                    $crate::NavInput::AnyButtonPress => $any,
                }
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw::{chromium_id, RawGamepad};
    use crate::repeat::GAMEPAD_REPEAT_INITIAL_DELAY;
    use crate::RawButton;

    /// The D-pad's buttons in the standard mapping.
    const DPAD_DOWN: usize = 13;
    const DPAD_RIGHT: usize = 15;

    fn holding(buttons: &[usize]) -> Gamepads {
        let pad = RawGamepad {
            id: chromium_id("Xbox 360 Controller", true, 0x045e, 0x028e),
            mapping: "standard",
            buttons: (0..17)
                .map(|button| RawButton::digital(buttons.contains(&button)))
                .collect(),
            axes: vec![0.; 4],
            can_vibrate: false,
        };
        Gamepads::from([(0, pad)])
    }

    #[test]
    fn a_fresh_direction_next_to_a_repeat_is_not_one() {
        let mut stream = NavInputStream::with_platform(Platform::Windows);
        stream.set_input_enabled(true);
        let mut directions = |buttons: &[usize], now| {
            let inputs = stream.pump_with(&holding(buttons), now);
            let directions = inputs.into_iter().filter_map(|input| match input {
                NavInput::Direction(direction) => Some(direction),
                _ => None,
            });
            directions
                .zip(stream.last_direction_repeats.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(directions(&[], 0), []);
        assert_eq!(directions(&[DPAD_DOWN], 1), [(Direction::Down, false)]);
        let mut both = directions(&[DPAD_DOWN, DPAD_RIGHT], 1 + GAMEPAD_REPEAT_INITIAL_DELAY);
        both.sort_by_key(|(_, repeats)| *repeats);
        assert_eq!(both, [(Direction::Right, false), (Direction::Down, true)]);
    }
}

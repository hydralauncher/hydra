//! The gamepad half of Big Picture's navigation input: which controller
//! inputs become a focus move, a press or a hold.
//!
//! The input handlers call into the navigation service (the shell's
//! `big_picture/nav`); here each of those calls is a [`NavAction`] handed to
//! a callback, whose answer stands for the call's return value:
//!
//! | `NavAction`      | What the shell does there                                                                | Answer                    |
//! |------------------|------------------------------------------------------------------------------------------|---------------------------|
//! | `RecoverFocus`   | `recover_gamepad_focus_or_fallback()`                                                    | true: the input is spent  |
//! | `Direction(d)`   | `if !trigger_screen_direction(d) { move_focus(d) }`                                      | ignored                   |
//! | `Press(A)`       | `trigger_primary() \|\| trigger_screen_press("a")`                                       | ignored                   |
//! | `Press(B)`       | `trigger_back_action()` (screen "b" action, else history back with the "back" sound)     | ignored                   |
//! | `Press(X / Y)`   | `trigger_item_press(b) \|\| trigger_screen_press(b)`                                     | ignored                   |
//! | `Press(Start / Select)` | `trigger_screen_press(b)`                                                         | ignored                   |
//! | `Hold(Start / Select)`  | `trigger_screen_hold(b)`                                                          | true: handled             |
//! | `Hold(other)`    | `trigger_item_hold(b) \|\| trigger_screen_hold(b)`                                       | true: handled             |
//!
//! A press is reported when the button is released, unless a hold was
//! handled meanwhile (400 ms); Y, which has no hold action anywhere, is
//! reported as soon as it goes down. The bumpers, triggers and stick clicks
//! are not handled here: the tabs, the virtual keyboard and the viewers
//! listen to [`GamepadEvent::ButtonPress`] themselves.

use crate::service::GamepadService;
use crate::types::{Button, Direction, GamepadEvent, StickSide};

/// How long a button stays down before its hold action is tried.
pub const HOLD_THRESHOLD_MS: u64 = 400;

/// The buttons with a press and hold session, in the order they are walked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HoldButton {
    A,
    B,
    X,
    Y,
    Start,
    Select,
}

impl HoldButton {
    pub const ALL: [HoldButton; 6] = [
        HoldButton::A,
        HoldButton::B,
        HoldButton::X,
        HoldButton::Y,
        HoldButton::Start,
        HoldButton::Select,
    ];

    /// The name the shell passes to `trigger_screen_press` and friends.
    pub fn as_str(self) -> &'static str {
        match self {
            HoldButton::A => "a",
            HoldButton::B => "b",
            HoldButton::X => "x",
            HoldButton::Y => "y",
            HoldButton::Start => "start",
            HoldButton::Select => "select",
        }
    }

    /// The controller button behind it ("select" is the Back button).
    pub fn button(self) -> Button {
        match self {
            HoldButton::A => Button::A,
            HoldButton::B => Button::B,
            HoldButton::X => Button::X,
            HoldButton::Y => Button::Y,
            HoldButton::Start => Button::Start,
            HoldButton::Select => Button::Back,
        }
    }

    /// Whether the press is reported as soon as the button goes down.
    fn presses_on_down(self) -> bool {
        self == HoldButton::Y
    }
}

/// One call into the navigation system. See the module documentation for
/// what each stands for and what the answer means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavAction {
    RecoverFocus,
    Direction(Direction),
    Press(HoldButton),
    Hold(HoldButton),
}

#[derive(Debug, Clone, Copy, Default)]
struct HoldSession {
    is_pressed: bool,
    hold_triggered: bool,
    press_dispatched: bool,
    /// When the hold timer is due.
    timer: Option<u64>,
}

/// The hold sessions and what the hold effect last saw.
#[derive(Debug)]
pub struct NavigationInput {
    sessions: [HoldSession; 6],
    /// Buttons that were down while input was off; they do nothing until
    /// released.
    ignored_pressed: [bool; 6],
    /// Whether input is active.
    input_active: bool,
    last_buttons: Option<[bool; 6]>,
    last_input_active: bool,
    last_active_gamepad: Option<Option<usize>>,
}

impl Default for NavigationInput {
    fn default() -> Self {
        Self::new()
    }
}

impl NavigationInput {
    pub fn new() -> Self {
        Self {
            sessions: [HoldSession::default(); 6],
            ignored_pressed: [false; 6],
            input_active: true,
            last_buttons: None,
            last_input_active: true,
            last_active_gamepad: None,
        }
    }

    pub fn input_active(&self) -> bool {
        self.input_active
    }

    /// Whether input is active changed: the window is (not) the focused,
    /// visible one, or Alt / Meta went down or up (the system switcher).
    /// Turns the service's input on or off with it; call
    /// [`NavigationInput::sync`] afterwards, as the hold effect reruns.
    pub fn set_input_active(&mut self, service: &mut GamepadService, active: bool) {
        self.input_active = active;
        service.set_input_enabled(active);
        if !active {
            self.reset_hold_sessions();
        }
    }

    /// Called when the focused item changes, when the active controller
    /// changes and when input goes off. A button still down afterwards does
    /// nothing more, until the hold effect runs again and starts a new
    /// session for it.
    pub fn reset_hold_sessions(&mut self) {
        for session in &mut self.sessions {
            session.is_pressed = false;
            session.hold_triggered = false;
            session.timer = None;
        }
    }

    /// When the next hold timer is due, if one runs.
    pub fn next_deadline(&self) -> Option<u64> {
        self.sessions
            .iter()
            .filter_map(|session| session.timer)
            .min()
    }

    /// The direction listeners: a D-pad press or a left stick move of the
    /// active controller (repeats included) moves the focus.
    pub fn on_event(&mut self, event: &GamepadEvent, act: &mut dyn FnMut(NavAction) -> bool) {
        let direction = match event {
            GamepadEvent::ButtonPress(press) if press.is_active_gamepad_event() => {
                match press.button {
                    Button::DpadUp => Direction::Up,
                    Button::DpadDown => Direction::Down,
                    Button::DpadLeft => Direction::Left,
                    Button::DpadRight => Direction::Right,
                    _ => return,
                }
            }
            GamepadEvent::StickMove(movement)
                if movement.is_active_gamepad_event() && movement.side == StickSide::Left =>
            {
                movement.direction
            }
            _ => return,
        };

        if !self.input_active {
            return;
        }
        if act(NavAction::RecoverFocus) {
            return;
        }
        act(NavAction::Direction(direction));
    }

    /// Runs the hold timers due by `now`: 400 ms after a button went down,
    /// its hold action is tried.
    pub fn run_timers(&mut self, now: u64, act: &mut dyn FnMut(NavAction) -> bool) {
        loop {
            let due = HoldButton::ALL
                .iter()
                .enumerate()
                .filter_map(|(slot, button)| {
                    let deadline = self.sessions[slot].timer?;
                    (deadline <= now).then_some((deadline, slot, *button))
                })
                .min_by_key(|(deadline, slot, _)| (*deadline, *slot));
            let Some((_, slot, button)) = due else { break };

            self.sessions[slot].timer = None;
            if act(NavAction::Hold(button)) {
                self.sessions[slot].hold_triggered = true;
            }
        }
    }

    /// The hold effect, which runs when one of the six buttons' pressed
    /// state or whether input is active changes. Call it after a
    /// [`GamepadEvent::StateChange`]; it does nothing when none of those
    /// changed since the last run.
    pub fn sync(
        &mut self,
        service: &GamepadService,
        now: u64,
        act: &mut dyn FnMut(NavAction) -> bool,
    ) {
        let buttons =
            HoldButton::ALL.map(|button| service.is_active_button_pressed(button.button()));
        let active_gamepad = service.active_gamepad_index();

        // A change of active controller resets the sessions before the hold
        // effect runs.
        let active_changed = self.last_active_gamepad != Some(active_gamepad);
        if active_changed {
            let first_run = self.last_active_gamepad.is_none();
            self.last_active_gamepad = Some(active_gamepad);
            if !first_run {
                self.reset_hold_sessions();
            }
        }

        if self.last_buttons == Some(buttons) && self.last_input_active == self.input_active {
            return;
        }
        self.last_buttons = Some(buttons);
        self.last_input_active = self.input_active;

        self.run_hold_effect(buttons, now, act);
    }

    /// Runs the hold effect whatever changed: it also reruns when the
    /// focused item changes and when the route changes. On a focus change
    /// the reset comes after it: call [`NavigationInput::focus_changed`].
    pub fn rerun(
        &mut self,
        service: &GamepadService,
        now: u64,
        act: &mut dyn FnMut(NavAction) -> bool,
    ) {
        let buttons =
            HoldButton::ALL.map(|button| service.is_active_button_pressed(button.button()));
        self.last_buttons = Some(buttons);
        self.last_input_active = self.input_active;
        self.run_hold_effect(buttons, now, act);
    }

    /// The focused item changed: the hold effect reruns, then the sessions
    /// are reset.
    pub fn focus_changed(
        &mut self,
        service: &GamepadService,
        now: u64,
        act: &mut dyn FnMut(NavAction) -> bool,
    ) {
        self.rerun(service, now, act);
        self.reset_hold_sessions();
    }

    fn run_hold_effect(
        &mut self,
        buttons: [bool; 6],
        now: u64,
        act: &mut dyn FnMut(NavAction) -> bool,
    ) {
        if !self.input_active {
            for (slot, pressed) in buttons.iter().enumerate() {
                if *pressed {
                    self.ignored_pressed[slot] = true;
                }
            }
            self.reset_hold_sessions();
            return;
        }

        if buttons.iter().any(|pressed| *pressed) && act(NavAction::RecoverFocus) {
            return;
        }

        for (slot, button) in HoldButton::ALL.into_iter().enumerate() {
            let is_pressed = buttons[slot];

            if self.ignored_pressed[slot] {
                if !is_pressed {
                    self.ignored_pressed[slot] = false;
                }
                continue;
            }

            let session = &mut self.sessions[slot];

            if is_pressed && !session.is_pressed {
                session.is_pressed = true;
                session.hold_triggered = false;
                session.press_dispatched = false;

                if button.presses_on_down() {
                    act(NavAction::Press(button));
                    self.sessions[slot].press_dispatched = true;
                    continue;
                }

                session.timer = Some(now + HOLD_THRESHOLD_MS);
                continue;
            }

            if !is_pressed && session.is_pressed {
                let dispatch = !session.hold_triggered && !session.press_dispatched;
                session.timer = None;
                if dispatch {
                    act(NavAction::Press(button));
                }
                let session = &mut self.sessions[slot];
                session.is_pressed = false;
                session.hold_triggered = false;
                session.press_dispatched = false;
                session.timer = None;
            }
        }
    }
}

/// The keyboard's arrow / WASD repeat: the first move on key down, then the
/// gamepad's initial delay and interval while the key is held (the OS key
/// repeat is ignored).
#[derive(Debug, Default)]
pub struct KeyDirectionRepeat {
    held: Option<Direction>,
    timer: Option<u64>,
}

impl KeyDirectionRepeat {
    /// A direction key went down. True when the focus should move now
    /// (false for the OS's auto-repeat and for a key already held).
    pub fn key_down(&mut self, direction: Direction, is_os_repeat: bool, now: u64) -> bool {
        if is_os_repeat || self.held == Some(direction) {
            return false;
        }
        self.held = Some(direction);
        self.timer = Some(now + crate::repeat::GAMEPAD_REPEAT_INITIAL_DELAY);
        true
    }

    /// A direction key went up.
    pub fn key_up(&mut self, direction: Direction) {
        if self.held == Some(direction) {
            self.stop();
        }
    }

    /// Stops the repeat: also on window blur, when input goes off and when
    /// an editable element has the focus at repeat time.
    pub fn stop(&mut self) {
        self.held = None;
        self.timer = None;
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.timer
    }

    /// The direction to move in when the repeat timer is due by `now`
    /// (once per call; the next repeat is one interval after this one).
    pub fn tick(&mut self, now: u64) -> Option<Direction> {
        let deadline = self.timer?;
        if deadline > now {
            return None;
        }
        self.timer = Some(deadline + crate::repeat::gamepad_repeat_interval());
        self.held
    }
}

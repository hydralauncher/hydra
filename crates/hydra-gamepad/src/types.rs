//! The gamepad service's buttons, axes, directions and events.

/// A Big Picture button. `as_str` is its name (the diagnostics overlay
/// prints it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Button {
    A,
    B,
    X,
    Y,
    LeftBumper,
    RightBumper,
    LeftTrigger,
    RightTrigger,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    LeftStickPress,
    RightStickPress,
    Back,
    Start,
    Home,
    Trackpad,
}

impl Button {
    pub const ALL: [Button; 18] = [
        Button::A,
        Button::B,
        Button::X,
        Button::Y,
        Button::LeftBumper,
        Button::RightBumper,
        Button::LeftTrigger,
        Button::RightTrigger,
        Button::DpadUp,
        Button::DpadDown,
        Button::DpadLeft,
        Button::DpadRight,
        Button::LeftStickPress,
        Button::RightStickPress,
        Button::Back,
        Button::Start,
        Button::Home,
        Button::Trackpad,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Button::A => "buttonA",
            Button::B => "buttonB",
            Button::X => "buttonX",
            Button::Y => "buttonY",
            Button::LeftBumper => "leftBumper",
            Button::RightBumper => "rightBumper",
            Button::LeftTrigger => "leftTrigger",
            Button::RightTrigger => "rightTrigger",
            Button::DpadUp => "dpadUp",
            Button::DpadDown => "dpadDown",
            Button::DpadLeft => "dpadLeft",
            Button::DpadRight => "dpadRight",
            Button::LeftStickPress => "leftStickPress",
            Button::RightStickPress => "rightStickPress",
            Button::Back => "back",
            Button::Start => "start",
            Button::Home => "home",
            Button::Trackpad => "trackpad",
        }
    }
}

/// A stick axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Axis {
    LeftStickX,
    LeftStickY,
    RightStickX,
    RightStickY,
}

impl Axis {
    pub fn as_str(self) -> &'static str {
        match self {
            Axis::LeftStickX => "leftStickX",
            Axis::LeftStickY => "leftStickY",
            Axis::RightStickX => "rightStickX",
            Axis::RightStickY => "rightStickY",
        }
    }
}

/// A stick or D-pad direction. A centred stick is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Left => "left",
            Direction::Right => "right",
            Direction::Up => "up",
            Direction::Down => "down",
        }
    }
}

/// Which stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StickSide {
    Left,
    Right,
}

impl StickSide {
    pub fn as_str(self) -> &'static str {
        match self {
            StickSide::Left => "left",
            StickSide::Right => "right",
        }
    }
}

/// Whether the service accepted an input, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputStatus {
    Accepted,
    IgnoredDuplicateWindow,
    IgnoredEcho,
    IgnoredInactive,
}

impl InputStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            InputStatus::Accepted => "accepted",
            InputStatus::IgnoredDuplicateWindow => "ignored-duplicate-window",
            InputStatus::IgnoredEcho => "ignored-echo",
            InputStatus::IgnoredInactive => "ignored-inactive",
        }
    }
}

/// What the service decided about an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputMeta {
    pub status: InputStatus,
    pub accepted: bool,
    pub active_gamepad_index: Option<usize>,
    pub previous_active_gamepad_index: Option<usize>,
    pub echo_of_gamepad_index: Option<usize>,
    pub echo_suppression_ms: Option<u64>,
}

impl InputMeta {
    /// Accepted, from the active controller: every Big Picture consumer
    /// drops an event that fails this.
    pub fn is_active_gamepad_event(&self, gamepad_index: usize) -> bool {
        self.accepted && Some(gamepad_index) == self.active_gamepad_index
    }
}

/// A press, or a repeat of a held D-pad direction or bumper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonPressEvent {
    pub gamepad_index: usize,
    pub button: Button,
    /// False for the press itself, true for the repeats the service's
    /// timers fire while the button stays down.
    pub repeat: bool,
    pub meta: InputMeta,
}

impl ButtonPressEvent {
    pub fn is_active_gamepad_event(&self) -> bool {
        self.meta.is_active_gamepad_event(self.gamepad_index)
    }
}

/// A stick entered a direction, or the repeat of one it is held in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StickMoveEvent {
    pub gamepad_index: usize,
    pub side: StickSide,
    pub direction: Direction,
    pub repeat: bool,
    pub meta: InputMeta,
}

impl StickMoveEvent {
    pub fn is_active_gamepad_event(&self) -> bool {
        self.meta.is_active_gamepad_event(self.gamepad_index)
    }
}

/// What the service's listeners are told, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamepadEvent {
    /// For the listeners of that button, and for every any-button listener
    /// (those fire whatever `meta` says).
    ButtonPress(ButtonPressEvent),
    /// For the listeners of that side and direction.
    StickMove(StickMoveEvent),
    /// A controller appeared or left, a mapped button or axis changed, or
    /// the active controller changed. Read the service's state again.
    StateChange,
}

/// A rumble: 200 ms of both motors at half strength by default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VibrationOptions {
    pub duration_ms: u64,
    pub weak_magnitude: f64,
    pub strong_magnitude: f64,
    /// `None`: the active controller.
    pub gamepad_index: Option<usize>,
}

impl Default for VibrationOptions {
    fn default() -> Self {
        Self {
            duration_ms: 200,
            weak_magnitude: 0.5,
            strong_magnitude: 0.5,
            gamepad_index: None,
        }
    }
}

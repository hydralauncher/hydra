//! The gamepad service, as a state machine on a clock the caller owns.
//!
//! [`GamepadService::poll`] is one frame's poll and
//! [`GamepadService::advance`] runs the repeat timers that are due; both
//! take the time in milliseconds, and the listeners' calls come back as
//! [`GamepadEvent`]s in the order they run. Nothing here reads a device or
//! a real clock.
//!
//! Timers fire at their deadline's time, not at the time `advance` is
//! called with: a repeat chain keeps its 81 ms period however coarsely the
//! caller ticks.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use regex::Regex;

use crate::layout::{gamepad_layout, AxisButtonDirection, Layout, Mapping, Platform};
use crate::raw::{Gamepads, RawButton, RawGamepad};
use crate::repeat::{gamepad_repeat_interval, GAMEPAD_REPEAT_INITIAL_DELAY};
use crate::types::{
    Axis, Button, ButtonPressEvent, Direction, GamepadEvent, InputMeta, InputStatus,
    StickMoveEvent, StickSide,
};

const STICKS_DEADZONE: f64 = 0.1;
const STICKS_DIRECTION_THRESHOLD: f64 = 0.5;
const STICKS_INITIAL_REPEAT_DELAY: u64 = GAMEPAD_REPEAT_INITIAL_DELAY;
const GAMEPAD_SWITCH_DUPLICATE_WINDOW: u64 = 250;
const BUTTON_ECHO_SUPPRESSION_WINDOW: u64 = 220;
const STICK_ECHO_SUPPRESSION_WINDOW: u64 = 320;
/// How long after a controller input the mouse may not take the input mode
/// back.
pub const RECENT_GAMEPAD_ACTIVITY_WINDOW: u64 = 350;
const AXIS_BUTTON_THRESHOLD: f64 = 0.5;
const AXIS_TRIGGER_THRESHOLD: f64 = 0.5;

/// A mapped button's state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonState {
    pub pressed: bool,
    pub value: f64,
    pub last_updated: u64,
}

/// A mapped axis's state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisState {
    pub value: f64,
    pub last_updated: u64,
}

/// A controller's mapped state.
#[derive(Debug, Clone, PartialEq)]
pub struct GamepadState {
    /// The controller's id.
    pub name: String,
    /// The layout's name.
    pub layout: &'static str,
    pub buttons: BTreeMap<Button, ButtonState>,
    pub axes: BTreeMap<Axis, AxisState>,
}

impl GamepadState {
    pub fn is_pressed(&self, button: Button) -> bool {
        self.buttons.get(&button).is_some_and(|state| state.pressed)
    }

    pub fn button_value(&self, button: Button) -> f64 {
        self.buttons.get(&button).map_or(0.0, |state| state.value)
    }

    pub fn axis_value(&self, axis: Axis) -> f64 {
        self.axes.get(&axis).map_or(0.0, |state| state.value)
    }
}

/// A connected controller: its slot, id and layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamepadInfo {
    pub index: usize,
    pub name: String,
    pub layout: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputDescriptor {
    Button(Button),
    Stick(StickSide, Direction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RepeatLane {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy)]
struct Timer {
    /// Creation order: two timers due at the same millisecond fire in the
    /// order they were set.
    seq: u64,
    deadline: u64,
}

#[derive(Debug, Default)]
struct StickState {
    direction: Option<Direction>,
    repeat_timer: Option<Timer>,
}

#[derive(Debug, Default)]
struct StickStateSet {
    left: StickState,
    right: StickState,
}

impl StickStateSet {
    fn side(&mut self, side: StickSide) -> &mut StickState {
        match side {
            StickSide::Left => &mut self.left,
            StickSide::Right => &mut self.right,
        }
    }
}

#[derive(Debug, Clone)]
struct EchoRecord {
    gamepad_index: usize,
    hardware_key: String,
    signature: InputDescriptor,
    accepted_at: u64,
}

#[derive(Debug, Clone, Copy)]
enum DueTimer {
    Button(usize, Button),
    Stick(usize, StickSide),
}

/// The controllers' mapped states, their repeats and the active controller.
pub struct GamepadService {
    platform: Platform,
    is_polling: bool,
    active_gamepad_index: Option<usize>,
    last_active_gamepad_switch_time: u64,
    /// `None` until the first input.
    last_gamepad_activity_time: Option<u64>,
    has_pending_active_gamepad_change: bool,
    input_enabled: bool,
    /// The ids of the connected controllers by index.
    gamepads: BTreeMap<usize, String>,
    gamepad_states: BTreeMap<usize, GamepadState>,
    layout_cache: HashMap<String, &'static Layout>,
    stick_states: HashMap<usize, StickStateSet>,
    button_repeat_timers: HashMap<usize, HashMap<Button, Timer>>,
    repeat_owners: HashMap<usize, HashMap<RepeatLane, InputDescriptor>>,
    repeat_candidates: HashMap<usize, HashMap<RepeatLane, Vec<InputDescriptor>>>,
    recent_accepted_inputs: Vec<EchoRecord>,
    timer_seq: u64,
    events: Vec<GamepadEvent>,
}

impl Default for GamepadService {
    fn default() -> Self {
        Self::new(Platform::current())
    }
}

impl GamepadService {
    /// `platform` picks the layout tables.
    pub fn new(platform: Platform) -> Self {
        Self {
            platform,
            is_polling: false,
            active_gamepad_index: None,
            last_active_gamepad_switch_time: 0,
            last_gamepad_activity_time: None,
            has_pending_active_gamepad_change: false,
            input_enabled: true,
            gamepads: BTreeMap::new(),
            gamepad_states: BTreeMap::new(),
            layout_cache: HashMap::new(),
            stick_states: HashMap::new(),
            button_repeat_timers: HashMap::new(),
            repeat_owners: HashMap::new(),
            repeat_candidates: HashMap::new(),
            recent_accepted_inputs: Vec::new(),
            timer_seq: 0,
            events: Vec::new(),
        }
    }

    // ---- The clock -------------------------------------------------------

    /// One frame: the controllers that left, the timers due by `now`, the
    /// controllers that appeared, then every controller's new state.
    /// Returns what the listeners are told.
    pub fn poll(&mut self, gamepads: &Gamepads, now: u64) -> Vec<GamepadEvent> {
        let disconnected: Vec<_> = self
            .gamepads
            .keys()
            .copied()
            .filter(|index| !gamepads.contains_key(index))
            .collect();
        for index in disconnected {
            self.handle_gamepad_disconnected(index);
        }
        self.run_timers(now);
        for (&index, gamepad) in gamepads {
            if !self.gamepads.contains_key(&index) {
                self.handle_gamepad_connected(index, &gamepad.id);
            }
        }

        if self.is_polling {
            for (&index, gamepad) in gamepads {
                self.update_gamepad_state(index, gamepad, now);
            }
        }

        std::mem::take(&mut self.events)
    }

    /// Runs the repeat timers due by `now` without polling (between two
    /// frames).
    pub fn advance(&mut self, now: u64) -> Vec<GamepadEvent> {
        self.run_timers(now);
        std::mem::take(&mut self.events)
    }

    /// When the next repeat timer is due, if one is set.
    pub fn next_deadline(&self) -> Option<u64> {
        let buttons = self
            .button_repeat_timers
            .values()
            .flat_map(|timers| timers.values())
            .map(|timer| timer.deadline);
        let sticks = self
            .stick_states
            .values()
            .flat_map(|set| [&set.left, &set.right])
            .filter_map(|stick| stick.repeat_timer.map(|timer| timer.deadline));
        buttons.chain(sticks).min()
    }

    fn run_timers(&mut self, now: u64) {
        loop {
            let mut next: Option<(Timer, DueTimer)> = None;
            let mut consider = |timer: Timer, due: DueTimer| {
                if timer.deadline > now {
                    return;
                }
                let earlier = next.is_none_or(|(best, _)| {
                    (timer.deadline, timer.seq) < (best.deadline, best.seq)
                });
                if earlier {
                    next = Some((timer, due));
                }
            };
            for (&index, timers) in &self.button_repeat_timers {
                for (&button, &timer) in timers {
                    consider(timer, DueTimer::Button(index, button));
                }
            }
            for (&index, set) in &self.stick_states {
                if let Some(timer) = set.left.repeat_timer {
                    consider(timer, DueTimer::Stick(index, StickSide::Left));
                }
                if let Some(timer) = set.right.repeat_timer {
                    consider(timer, DueTimer::Stick(index, StickSide::Right));
                }
            }

            let Some((timer, due)) = next else { break };
            match due {
                DueTimer::Button(index, button) => {
                    self.clear_button_repeat_timer(index, button);
                    self.fire_button_repeat(index, button, timer.deadline);
                }
                DueTimer::Stick(index, side) => {
                    let stick = self.stick_state(index, side);
                    stick.repeat_timer = None;
                    if let Some(direction) = stick.direction {
                        self.fire_stick_repeat(index, side, direction, timer.deadline);
                    }
                }
            }
        }
    }

    fn new_timer(&mut self, deadline: u64) -> Timer {
        self.timer_seq += 1;
        Timer {
            seq: self.timer_seq,
            deadline,
        }
    }

    // ---- Connections -----------------------------------------------------

    /// A controller appeared: polling starts.
    fn handle_gamepad_connected(&mut self, index: usize, id: &str) {
        self.gamepads.insert(index, id.to_owned());
        if !self.is_polling {
            self.is_polling = true;
        }
        self.notify_state_change();
    }

    /// A controller left: its state and timers go, and polling stops with
    /// the last one.
    fn handle_gamepad_disconnected(&mut self, index: usize) {
        self.gamepads.remove(&index);
        self.gamepad_states.remove(&index);

        if self.active_gamepad_index == Some(index) {
            self.active_gamepad_index = None;
        }

        self.clear_timers_for_gamepad(index);
        self.stick_states.remove(&index);
        self.recent_accepted_inputs
            .retain(|input| input.gamepad_index != index);

        if self.gamepads.is_empty() {
            self.stop_polling();
        }

        self.notify_state_change();
    }

    fn stop_polling(&mut self) {
        if !self.is_polling {
            return;
        }
        self.is_polling = false;
        self.clear_all_timers();
    }

    // ---- Buttons ---------------------------------------------------------

    /// A mapped button's new state. A press is an input; a release ends
    /// its repeat.
    fn update_button_state(&mut self, index: usize, button: Button, raw: RawButton, now: u64) {
        let Some(state) = self.gamepad_states.get_mut(&index) else {
            return;
        };
        let previous = state.buttons.get(&button).copied();
        if previous.is_some_and(|prev| prev.pressed == raw.pressed && prev.value == raw.value) {
            return;
        }
        state.buttons.insert(
            button,
            ButtonState {
                pressed: raw.pressed,
                value: raw.value,
                last_updated: now,
            },
        );

        if !self.input_enabled {
            return;
        }

        let was_pressed = previous.is_some_and(|prev| prev.pressed);

        if raw.pressed && !was_pressed {
            let input = InputDescriptor::Button(button);
            let meta = self.resolve_gamepad_input(index, true, input, now);
            self.trigger_button_press(index, button, false, meta);

            if meta.accepted {
                self.mark_gamepad_activity(now);
                self.claim_repeat_ownership(index, input);
                self.setup_button_repeat(index, button, now);
            }
        }

        if !raw.pressed && was_pressed {
            self.release_repeat_ownership(index, InputDescriptor::Button(button), now);
            self.clear_button_repeat_timer(index, button);
        }
    }

    fn is_repeatable_button(button: Button) -> bool {
        matches!(
            button,
            Button::DpadUp
                | Button::DpadDown
                | Button::DpadLeft
                | Button::DpadRight
                | Button::LeftBumper
                | Button::RightBumper
        )
    }

    fn is_button_pressed(&self, index: usize, button: Button) -> bool {
        self.gamepad_states
            .get(&index)
            .is_some_and(|state| state.is_pressed(button))
    }

    fn repeat_lane(input: InputDescriptor) -> Option<RepeatLane> {
        match input {
            InputDescriptor::Button(
                Button::DpadLeft | Button::DpadRight | Button::LeftBumper | Button::RightBumper,
            ) => Some(RepeatLane::Horizontal),
            InputDescriptor::Button(Button::DpadUp | Button::DpadDown) => {
                Some(RepeatLane::Vertical)
            }
            InputDescriptor::Button(_) => None,
            InputDescriptor::Stick(_, Direction::Left | Direction::Right) => {
                Some(RepeatLane::Horizontal)
            }
            InputDescriptor::Stick(_, Direction::Up | Direction::Down) => {
                Some(RepeatLane::Vertical)
            }
        }
    }

    fn clear_repeat_for_input(&mut self, index: usize, input: InputDescriptor) {
        match input {
            InputDescriptor::Button(button) => self.clear_button_repeat_timer(index, button),
            InputDescriptor::Stick(side, _) => self.stick_state(index, side).repeat_timer = None,
        }
    }

    fn is_input_still_active(&mut self, index: usize, input: InputDescriptor) -> bool {
        match input {
            InputDescriptor::Button(button) => self.is_button_pressed(index, button),
            InputDescriptor::Stick(side, direction) => {
                self.stick_state(index, side).direction == Some(direction)
            }
        }
    }

    /// The input that gets its lane back repeats at the steady rate,
    /// without a new initial delay.
    fn resume_repeat_for_input(&mut self, index: usize, input: InputDescriptor, now: u64) {
        match input {
            InputDescriptor::Button(button) => {
                self.clear_button_repeat_timer(index, button);
                self.schedule_button_repeat(index, button, now);
            }
            InputDescriptor::Stick(side, _) => {
                self.stick_state(index, side).repeat_timer = None;
                self.schedule_stick_repeat(index, side, now);
            }
        }
    }

    /// The newest input of a lane (horizontal: D-pad left / right, bumpers,
    /// a stick's left / right; vertical: the rest) is the only one that
    /// repeats.
    fn claim_repeat_ownership(&mut self, index: usize, input: InputDescriptor) {
        let Some(lane) = Self::repeat_lane(input) else {
            return;
        };

        let previous_owner = self
            .repeat_owners
            .entry(index)
            .or_default()
            .get(&lane)
            .copied();
        let candidates = self
            .repeat_candidates
            .entry(index)
            .or_default()
            .entry(lane)
            .or_default();
        candidates.retain(|candidate| *candidate != input);
        candidates.push(input);

        if let Some(previous) = previous_owner.filter(|previous| *previous != input) {
            self.clear_repeat_for_input(index, previous);
        }

        self.repeat_owners
            .entry(index)
            .or_default()
            .insert(lane, input);
    }

    /// The lane goes back to the most recent candidate that is still held.
    fn release_repeat_ownership(&mut self, index: usize, input: InputDescriptor, now: u64) {
        let Some(lane) = Self::repeat_lane(input) else {
            return;
        };
        if !self.repeat_owners.contains_key(&index) {
            return;
        }

        let mut next_candidates = Vec::new();
        if let Some(candidates) = self.repeat_candidates.get_mut(&index) {
            if let Some(lane_candidates) = candidates.get_mut(&lane) {
                lane_candidates.retain(|candidate| *candidate != input);
                next_candidates = lane_candidates.clone();
            }
            if next_candidates.is_empty() {
                candidates.remove(&lane);
            }
            if candidates.is_empty() {
                self.repeat_candidates.remove(&index);
            }
        }

        let current_owner = self
            .repeat_owners
            .get(&index)
            .and_then(|owners| owners.get(&lane))
            .copied();
        if current_owner != Some(input) {
            return;
        }

        let restored = next_candidates
            .iter()
            .rev()
            .copied()
            .find(|candidate| self.is_input_still_active(index, *candidate));

        match restored {
            Some(owner) => {
                self.repeat_owners
                    .entry(index)
                    .or_default()
                    .insert(lane, owner);
                self.resume_repeat_for_input(index, owner, now);
            }
            None => {
                if let Some(owners) = self.repeat_owners.get_mut(&index) {
                    owners.remove(&lane);
                }
            }
        }

        if self
            .repeat_owners
            .get(&index)
            .is_some_and(|owners| owners.is_empty())
        {
            self.repeat_owners.remove(&index);
        }
    }

    fn is_repeat_owner(&self, index: usize, input: InputDescriptor) -> bool {
        let Some(lane) = Self::repeat_lane(input) else {
            return false;
        };
        self.repeat_owners
            .get(&index)
            .and_then(|owners| owners.get(&lane))
            .is_some_and(|owner| *owner == input)
    }

    /// The first repeat comes after the initial delay.
    fn setup_button_repeat(&mut self, index: usize, button: Button, now: u64) {
        if !self.input_enabled || !Self::is_repeatable_button(button) {
            return;
        }
        self.clear_button_repeat_timer(index, button);
        let timer = self.new_timer(now + STICKS_INITIAL_REPEAT_DELAY);
        self.button_repeat_timers
            .entry(index)
            .or_default()
            .insert(button, timer);
    }

    /// The next repeat, one interval from `now`.
    fn schedule_button_repeat(&mut self, index: usize, button: Button, now: u64) {
        let timer = self.new_timer(now + gamepad_repeat_interval());
        self.button_repeat_timers
            .entry(index)
            .or_default()
            .insert(button, timer);
    }

    /// The body of both button timers (the initial delay's and the
    /// repeat's are the same but for where they come from).
    fn fire_button_repeat(&mut self, index: usize, button: Button, now: u64) {
        let input = InputDescriptor::Button(button);
        if !self.input_enabled
            || !self.is_button_pressed(index, button)
            || !self.is_repeat_owner(index, input)
        {
            return;
        }

        let meta = self.resolve_gamepad_input(index, false, input, now);
        self.trigger_button_press(index, button, true, meta);

        if meta.accepted {
            self.mark_gamepad_activity(now);
            self.schedule_button_repeat(index, button, now);
        }
    }

    fn clear_button_repeat_timer(&mut self, index: usize, button: Button) {
        let Some(timers) = self.button_repeat_timers.get_mut(&index) else {
            return;
        };
        if timers.remove(&button).is_none() {
            return;
        }
        if timers.is_empty() {
            self.button_repeat_timers.remove(&index);
        }
    }

    fn trigger_button_press(
        &mut self,
        index: usize,
        button: Button,
        repeat: bool,
        meta: InputMeta,
    ) {
        self.events
            .push(GamepadEvent::ButtonPress(ButtonPressEvent {
                gamepad_index: index,
                button,
                repeat,
                meta,
            }));
    }

    fn notify_state_change(&mut self) {
        self.events.push(GamepadEvent::StateChange);
    }

    // ---- Mapping ---------------------------------------------------------

    fn normalize_axis_value(value: f64, min: f64, max: f64) -> f64 {
        if max == min {
            return 0.0;
        }
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    }

    /// Half of an axis as a button.
    fn axis_button_state(
        gamepad: &RawGamepad,
        axis: usize,
        direction: AxisButtonDirection,
        threshold: Option<f64>,
    ) -> Option<RawButton> {
        let axis_state = *gamepad.axes.get(axis)?;
        let threshold = threshold.unwrap_or(AXIS_BUTTON_THRESHOLD);
        let directional = match direction {
            AxisButtonDirection::Negative => -axis_state,
            AxisButtonDirection::Positive => axis_state,
        };
        Some(RawButton {
            pressed: directional >= threshold,
            value: directional.clamp(0.0, 1.0),
        })
    }

    /// A whole axis as an analog button.
    fn axis_trigger_state(
        gamepad: &RawGamepad,
        axis: usize,
        min: Option<f64>,
        max: Option<f64>,
        threshold: Option<f64>,
    ) -> Option<RawButton> {
        let axis_state = *gamepad.axes.get(axis)?;
        let value = Self::normalize_axis_value(axis_state, min.unwrap_or(-1.0), max.unwrap_or(1.0));
        Some(RawButton {
            pressed: value >= threshold.unwrap_or(AXIS_TRIGGER_THRESHOLD),
            value,
        })
    }

    /// A raw axis, inverted if asked, with the stick dead zone applied.
    fn physical_axis_value(gamepad: &RawGamepad, index: usize, invert: bool) -> Option<f64> {
        let mut axis_state = *gamepad.axes.get(index)?;
        if invert {
            axis_state = -axis_state;
        }
        if axis_state.abs() < STICKS_DEADZONE {
            axis_state = 0.0;
        }
        Some(axis_state)
    }

    /// Stores a mapped button's state; true when it changed.
    fn update_mapped_button_state(
        &mut self,
        index: usize,
        button: Button,
        raw: RawButton,
        now: u64,
    ) -> bool {
        let previous = self
            .gamepad_states
            .get(&index)
            .and_then(|state| state.buttons.get(&button));
        if previous.is_some_and(|prev| prev.pressed == raw.pressed && prev.value == raw.value) {
            return false;
        }
        self.update_button_state(index, button, raw, now);
        true
    }

    /// Stores a mapped axis's value; true when it changed. An axis only
    /// counts as changed past 0.01.
    fn update_mapped_axis_state(&mut self, index: usize, axis: Axis, value: f64, now: u64) -> bool {
        let Some(state) = self.gamepad_states.get_mut(&index) else {
            return false;
        };
        if state
            .axes
            .get(&axis)
            .is_some_and(|prev| (prev.value - value).abs() <= 0.01)
        {
            return false;
        }
        state.axes.insert(
            axis,
            AxisState {
                value,
                last_updated: now,
            },
        );
        true
    }

    fn layout_for(&mut self, id: &str) -> &'static Layout {
        if let Some(layout) = self.layout_cache.get(id) {
            return layout;
        }
        let layout = gamepad_layout(id, self.platform);
        self.layout_cache.insert(id.to_owned(), layout);
        layout
    }

    /// Reads one controller's sample through its layout.
    fn update_gamepad_state(&mut self, index: usize, gamepad: &RawGamepad, now: u64) {
        let layout = self.layout_for(&gamepad.id);

        if let std::collections::btree_map::Entry::Vacant(entry) = self.gamepad_states.entry(index)
        {
            entry.insert(GamepadState {
                name: gamepad.id.clone(),
                layout: layout.name,
                buttons: BTreeMap::new(),
                axes: BTreeMap::new(),
            });
            self.notify_state_change();
        }

        let mut has_state_changed = false;
        let (mut left, mut right) = ((0.0, 0.0), (0.0, 0.0));

        for mapping in &layout.mappings {
            let changed = match *mapping {
                Mapping::Button {
                    index: source,
                    button,
                } => match gamepad.buttons.get(source) {
                    Some(raw) => self.update_mapped_button_state(index, button, *raw, now),
                    None => false,
                },
                Mapping::AxisButton {
                    axis,
                    direction,
                    button,
                    threshold,
                } => match Self::axis_button_state(gamepad, axis, direction, threshold) {
                    Some(raw) => self.update_mapped_button_state(index, button, raw, now),
                    None => false,
                },
                Mapping::AxisTrigger {
                    axis,
                    button,
                    min,
                    max,
                    threshold,
                } => match Self::axis_trigger_state(gamepad, axis, min, max, threshold) {
                    Some(raw) => self.update_mapped_button_state(index, button, raw, now),
                    None => false,
                },
                Mapping::Axis {
                    index: source,
                    axis,
                    invert,
                } => match Self::physical_axis_value(gamepad, source, invert) {
                    Some(value) => {
                        match axis {
                            Axis::LeftStickX => left.0 = value,
                            Axis::LeftStickY => left.1 = value,
                            Axis::RightStickX => right.0 = value,
                            Axis::RightStickY => right.1 = value,
                        }
                        self.update_mapped_axis_state(index, axis, value, now)
                    }
                    None => false,
                },
            };
            has_state_changed = changed || has_state_changed;
        }

        self.update_stick_state(index, StickSide::Left, left, now);
        self.update_stick_state(index, StickSide::Right, right, now);

        if has_state_changed || self.has_pending_active_gamepad_change {
            self.has_pending_active_gamepad_change = false;
            self.notify_state_change();
        }
    }

    // ---- Sticks ----------------------------------------------------------

    fn stick_state(&mut self, index: usize, side: StickSide) -> &mut StickState {
        self.stick_states.entry(index).or_default().side(side)
    }

    /// A stick past half way points in its dominant direction; entering a
    /// direction is an input, like a button press.
    fn update_stick_state(
        &mut self,
        index: usize,
        side: StickSide,
        position: (f64, f64),
        now: u64,
    ) {
        let previous = self.stick_state(index, side).direction;

        let magnitude = position.0.hypot(position.1);
        let new_direction = if magnitude > STICKS_DIRECTION_THRESHOLD {
            dominant_direction(position)
        } else {
            None
        };

        if new_direction == previous {
            return;
        }

        self.stick_state(index, side).repeat_timer = None;

        if let Some(previous) = previous {
            self.release_repeat_ownership(index, InputDescriptor::Stick(side, previous), now);
        }

        self.stick_state(index, side).direction = new_direction;

        let Some(direction) = new_direction else {
            return;
        };
        if !self.input_enabled {
            return;
        }

        let input = InputDescriptor::Stick(side, direction);
        let meta = self.resolve_gamepad_input(index, true, input, now);
        self.trigger_stick_move(index, side, direction, false, meta);

        if meta.accepted {
            self.mark_gamepad_activity(now);
            self.claim_repeat_ownership(index, input);
            // The first repeat comes after the initial delay.
            let timer = self.new_timer(now + STICKS_INITIAL_REPEAT_DELAY);
            self.stick_state(index, side).repeat_timer = Some(timer);
        }
    }

    /// The next repeat, one interval from `now`.
    fn schedule_stick_repeat(&mut self, index: usize, side: StickSide, now: u64) {
        let timer = self.new_timer(now + gamepad_repeat_interval());
        self.stick_state(index, side).repeat_timer = Some(timer);
    }

    /// The body of both stick timers. A timer never outlives the direction
    /// it was set for (a change of direction clears it), so the stick's
    /// current direction is the timer's.
    fn fire_stick_repeat(&mut self, index: usize, side: StickSide, direction: Direction, now: u64) {
        let input = InputDescriptor::Stick(side, direction);
        if !self.input_enabled || !self.is_repeat_owner(index, input) {
            return;
        }

        let meta = self.resolve_gamepad_input(index, false, input, now);
        self.trigger_stick_move(index, side, direction, true, meta);

        if meta.accepted {
            self.mark_gamepad_activity(now);
            self.schedule_stick_repeat(index, side, now);
        }
    }

    fn trigger_stick_move(
        &mut self,
        index: usize,
        side: StickSide,
        direction: Direction,
        repeat: bool,
        meta: InputMeta,
    ) {
        self.events.push(GamepadEvent::StickMove(StickMoveEvent {
            gamepad_index: index,
            side,
            direction,
            repeat,
            meta,
        }));
    }

    // ---- Timers' bookkeeping ---------------------------------------------

    /// Drops every timer. It drops the sticks' states too, so a stick still
    /// held when input comes back enters its direction again.
    fn clear_all_timers(&mut self) {
        self.stick_states.clear();
        self.button_repeat_timers.clear();
        self.repeat_owners.clear();
        self.repeat_candidates.clear();
    }

    /// Drops one controller's timers.
    fn clear_timers_for_gamepad(&mut self, index: usize) {
        if let Some(set) = self.stick_states.get_mut(&index) {
            set.left.repeat_timer = None;
            set.right.repeat_timer = None;
        }
        self.button_repeat_timers.remove(&index);
        self.repeat_owners.remove(&index);
        self.repeat_candidates.remove(&index);
    }

    // ---- The public state ------------------------------------------------

    /// One controller's mapped state.
    pub fn state(&self, index: usize) -> Option<&GamepadState> {
        self.gamepad_states.get(&index)
    }

    /// Every controller's mapped state.
    pub fn states(&self) -> &BTreeMap<usize, GamepadState> {
        &self.gamepad_states
    }

    /// The slot of the controller that is listened to.
    pub fn active_gamepad_index(&self) -> Option<usize> {
        self.active_gamepad_index
    }

    /// The controller that is listened to.
    pub fn active_gamepad(&self) -> Option<GamepadInfo> {
        let index = self.active_gamepad_index?;
        let state = self.gamepad_states.get(&index)?;
        Some(GamepadInfo {
            index,
            name: state.name.clone(),
            layout: state.layout,
        })
    }

    /// Every connected controller.
    pub fn connected_gamepads(&self) -> Vec<GamepadInfo> {
        self.gamepad_states
            .iter()
            .map(|(&index, state)| GamepadInfo {
                index,
                name: state.name.clone(),
                layout: state.layout,
            })
            .collect()
    }

    /// Whether a controller is connected.
    pub fn has_gamepad_connected(&self) -> bool {
        !self.gamepad_states.is_empty()
    }

    /// Whether the active controller's button is down.
    pub fn is_active_button_pressed(&self, button: Button) -> bool {
        self.active_state()
            .is_some_and(|state| state.is_pressed(button))
    }

    /// The active controller's button value.
    pub fn active_button_value(&self, button: Button) -> f64 {
        self.active_state()
            .map_or(0.0, |state| state.button_value(button))
    }

    /// The active controller's axis value.
    pub fn active_axis_value(&self, axis: Axis) -> f64 {
        self.active_state()
            .map_or(0.0, |state| state.axis_value(axis))
    }

    fn active_state(&self) -> Option<&GamepadState> {
        self.gamepad_states.get(&self.active_gamepad_index?)
    }

    /// Turns input on or off. Input is off while the window is not the
    /// focused, visible one, and while Alt or Meta is held. The states keep
    /// following the controllers; no press, move or repeat is reported.
    pub fn set_input_enabled(&mut self, enabled: bool) {
        if self.input_enabled == enabled {
            return;
        }
        self.input_enabled = enabled;
        if !enabled {
            self.clear_all_timers();
            self.recent_accepted_inputs.clear();
        }
    }

    pub fn input_enabled(&self) -> bool {
        self.input_enabled
    }

    /// Records a controller input at `now`.
    pub fn mark_gamepad_activity(&mut self, now: u64) {
        self.last_gamepad_activity_time = Some(now);
    }

    /// Whether an input came within [`RECENT_GAMEPAD_ACTIVITY_WINDOW`].
    pub fn was_gamepad_recently_active(&self, now: u64) -> bool {
        self.was_gamepad_recently_active_within(RECENT_GAMEPAD_ACTIVITY_WINDOW, now)
    }

    /// Whether an input came within `window_ms` of `now`.
    pub fn was_gamepad_recently_active_within(&self, window_ms: u64, now: u64) -> bool {
        self.last_gamepad_activity_time
            .is_some_and(|last| now.saturating_sub(last) <= window_ms)
    }

    /// Whether any button of any controller is down.
    pub fn is_any_gamepad_button_pressed(&self) -> bool {
        self.gamepad_states
            .values()
            .any(|state| state.buttons.values().any(|button| button.pressed))
    }

    /// Makes `index` the active controller. Returns the state change it
    /// announces.
    pub fn set_active_gamepad_index(
        &mut self,
        index: Option<usize>,
        now: u64,
    ) -> Vec<GamepadEvent> {
        if self.active_gamepad_index != index {
            self.active_gamepad_index = index;
            self.last_active_gamepad_switch_time = now;
            self.has_pending_active_gamepad_change = false;
            self.notify_state_change();
        }
        std::mem::take(&mut self.events)
    }

    /// The controller a rumble goes to (the given one, or the active one),
    /// if connected.
    pub fn vibration_target(&self, gamepad_index: Option<usize>) -> Option<usize> {
        let index = gamepad_index.or(self.active_gamepad_index)?;
        self.gamepads.contains_key(&index).then_some(index)
    }

    // ---- Which controller is listened to ---------------------------------

    /// `vendor:product` out of the id, when it has them (an XInput id does
    /// not).
    fn gamepad_hardware_key(&self, index: usize) -> Option<String> {
        static PATTERN: OnceLock<Regex> = OnceLock::new();
        let pattern = PATTERN.get_or_init(|| {
            Regex::new(r"(?i)Vendor:\s*([0-9a-f]{4})\s+Product:\s*([0-9a-f]{4})")
                .expect("the vendor / product pattern")
        });
        let id = self
            .gamepads
            .get(&index)
            .map(String::as_str)
            .or_else(|| self.gamepad_states.get(&index).map(|s| s.name.as_str()))?;
        let captures = pattern.captures(id)?;
        Some(format!(
            "{}:{}",
            captures[1].to_lowercase(),
            captures[2].to_lowercase()
        ))
    }

    fn echo_suppression_window(input: InputDescriptor) -> u64 {
        match input {
            InputDescriptor::Button(_) => BUTTON_ECHO_SUPPRESSION_WINDOW,
            InputDescriptor::Stick(..) => STICK_ECHO_SUPPRESSION_WINDOW,
        }
    }

    fn prune_recent_accepted_inputs(&mut self, now: u64) {
        let max_window = BUTTON_ECHO_SUPPRESSION_WINDOW.max(STICK_ECHO_SUPPRESSION_WINDOW);
        self.recent_accepted_inputs
            .retain(|input| now.saturating_sub(input.accepted_at) <= max_window);
    }

    fn record_accepted_input(&mut self, index: usize, input: InputDescriptor, now: u64) {
        let Some(hardware_key) = self.gamepad_hardware_key(index) else {
            return;
        };
        self.prune_recent_accepted_inputs(now);
        self.recent_accepted_inputs.push(EchoRecord {
            gamepad_index: index,
            hardware_key,
            signature: input,
            accepted_at: now,
        });
    }

    /// The same input, just accepted from another slot that is the same
    /// hardware (one controller seen twice, for instance through a
    /// remapper's virtual device).
    fn find_echo_input(
        &mut self,
        index: usize,
        input: InputDescriptor,
        now: u64,
    ) -> Option<(usize, u64)> {
        let hardware_key = self.gamepad_hardware_key(index)?;
        self.prune_recent_accepted_inputs(now);
        let window = Self::echo_suppression_window(input);

        self.recent_accepted_inputs.iter().rev().find_map(|recent| {
            let elapsed = now.saturating_sub(recent.accepted_at);
            (recent.gamepad_index != index
                && recent.hardware_key == hardware_key
                && recent.signature == input
                && elapsed <= window)
                .then_some((recent.gamepad_index, elapsed))
        })
    }

    /// Only the active controller's inputs count. A press or a stick move
    /// from another one makes that one active, unless the active one changed
    /// less than 250 ms ago or the input is an echo; a repeat never switches.
    fn resolve_gamepad_input(
        &mut self,
        index: usize,
        allow_switch: bool,
        input: InputDescriptor,
        now: u64,
    ) -> InputMeta {
        let previous = self.active_gamepad_index;
        let meta = |status: InputStatus, active: Option<usize>| InputMeta {
            status,
            accepted: status == InputStatus::Accepted,
            active_gamepad_index: active,
            previous_active_gamepad_index: previous,
            echo_of_gamepad_index: None,
            echo_suppression_ms: None,
        };

        if previous == Some(index) {
            if allow_switch {
                self.record_accepted_input(index, input, now);
            }
            return meta(InputStatus::Accepted, previous);
        }

        if !allow_switch {
            return meta(InputStatus::IgnoredInactive, previous);
        }

        let within_duplicate_window = previous.is_some()
            && now.saturating_sub(self.last_active_gamepad_switch_time)
                < GAMEPAD_SWITCH_DUPLICATE_WINDOW;
        if within_duplicate_window {
            return meta(InputStatus::IgnoredDuplicateWindow, previous);
        }

        let echo = match previous {
            None => None,
            Some(_) => self.find_echo_input(index, input, now),
        };
        if let Some((echo_of, elapsed)) = echo {
            return InputMeta {
                echo_of_gamepad_index: Some(echo_of),
                echo_suppression_ms: Some(elapsed),
                ..meta(InputStatus::IgnoredEcho, previous)
            };
        }

        self.active_gamepad_index = Some(index);
        self.last_active_gamepad_switch_time = now;
        self.has_pending_active_gamepad_change = true;
        self.record_accepted_input(index, input, now);

        meta(InputStatus::Accepted, Some(index))
    }
}

/// The axis the stick leans on most. Up and down are tried first, so an
/// exact diagonal is vertical.
fn dominant_direction((x, y): (f64, f64)) -> Option<Direction> {
    let magnitude = x.hypot(y);
    if magnitude < STICKS_DEADZONE {
        return None;
    }
    let (nx, ny) = (x / magnitude, y / magnitude);
    let projections = [
        (Direction::Up, -ny),
        (Direction::Down, ny),
        (Direction::Left, -nx),
        (Direction::Right, nx),
    ];
    let mut best: (Option<Direction>, f64) = (None, f64::NEG_INFINITY);
    for (direction, projection) in projections {
        if projection > best.1 {
            best = (Some(direction), projection);
        }
    }
    best.0
}

//! What a Big Picture window holds: the service and the navigation input,
//! pumped from the hub's samples on the UI thread.
//!
//! ```ignore
//! let hub = GamepadHub::start();
//! hub.set_waker(move || ui_thread::spawn(|cx| big_picture::pump(cx)));
//! let mut input = BigPictureInput::new();
//!
//! // On the UI thread, when woken:
//! let events = input.pump(&hub, &mut |action| match action {
//!     NavAction::RecoverFocus => recover_gamepad_focus_or_fallback(),
//!     NavAction::Direction(d) => { if !trigger_screen_direction(d) { move_focus(d) } false }
//!     NavAction::Press(button) => { dispatch_press(button); false }
//!     NavAction::Hold(button) => dispatch_hold(button),
//! });
//! for event in events { /* tabs, viewers, the virtual keyboard, input mode */ }
//! ```

use crate::backend::layout_platform;
use crate::hub::GamepadHub;
use crate::layout::Platform;
use crate::navigation::{NavAction, NavigationInput};
use crate::raw::Gamepads;
use crate::service::GamepadService;
use crate::types::{GamepadEvent, VibrationOptions};

pub struct BigPictureInput {
    pub service: GamepadService,
    pub navigation: NavigationInput,
}

impl Default for BigPictureInput {
    fn default() -> Self {
        Self::new()
    }
}

impl BigPictureInput {
    /// For the hub's default backends.
    pub fn new() -> Self {
        Self::with_platform(layout_platform())
    }

    pub fn with_platform(platform: Platform) -> Self {
        Self {
            service: GamepadService::new(platform),
            navigation: NavigationInput::new(),
        }
    }

    /// Reads the hub's latest sample, runs everything due and asks the hub
    /// for the next wake. Returns the service's events for the listeners
    /// the navigation input is not (bumpers, triggers, stick clicks, the
    /// input mode's "any button", the diagnostics overlay).
    pub fn pump(
        &mut self,
        hub: &GamepadHub,
        act: &mut dyn FnMut(NavAction) -> bool,
    ) -> Vec<GamepadEvent> {
        let now = hub.now_ms();
        let events = self.pump_with(&hub.gamepads(), now, act);
        hub.wake_at(self.next_deadline());
        events
    }

    /// [`BigPictureInput::pump`] on a given sample and time.
    pub fn pump_with(
        &mut self,
        gamepads: &Gamepads,
        now: u64,
        act: &mut dyn FnMut(NavAction) -> bool,
    ) -> Vec<GamepadEvent> {
        self.navigation.run_timers(now, act);

        let events = self.service.poll(gamepads, now);
        for event in &events {
            self.navigation.on_event(event, act);
        }
        // After the frame's polls, the hold effect runs once on the buttons
        // as they are now.
        self.navigation.sync(&self.service, now, act);
        events
    }

    /// Whether input is active: false while the window is not the focused,
    /// visible one, and while Alt or Meta is down. Pump afterwards.
    pub fn set_input_active(&mut self, active: bool) {
        self.navigation.set_input_active(&mut self.service, active);
    }

    /// The focused navigation item changed.
    pub fn focus_changed(&mut self, now: u64, act: &mut dyn FnMut(NavAction) -> bool) {
        self.navigation.focus_changed(&self.service, now, act);
    }

    /// The earliest repeat or hold timer.
    pub fn next_deadline(&self) -> Option<u64> {
        match (
            self.service.next_deadline(),
            self.navigation.next_deadline(),
        ) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Rumbles the controller `options` names, else the active one.
    pub fn vibrate(&self, hub: &GamepadHub, options: VibrationOptions) {
        if let Some(index) = self.service.vibration_target(options.gamepad_index) {
            hub.vibrate(
                index,
                options.duration_ms,
                options.weak_magnitude,
                options.strong_magnitude,
            );
        }
    }
}

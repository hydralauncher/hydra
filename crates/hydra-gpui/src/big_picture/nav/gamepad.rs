//! The controllers wired to the navigation input: while the window is open
//! the app's hub (`crate::controllers`) wakes it onto the UI thread when a
//! sample changes or a repeat is due, and the inputs are dispatched as
//! [`super::input::NavInput`].

use std::cell::RefCell;

use gpui::{AnyWindowHandle, App};
use hydra_gamepad::NavInputStream;

use super::input::{self, NavInput};
use crate::controllers;

struct Pad {
    window: AnyWindowHandle,
    stream: NavInputStream,
}

thread_local! {
    static PAD: RefCell<Option<Pad>> = const { RefCell::new(None) };
}

pub fn start(window: AnyWindowHandle) {
    PAD.with(|pad| {
        *pad.borrow_mut() = Some(Pad {
            window,
            stream: NavInputStream::new(),
        })
    });
}

/// The window closed.
pub fn stop() {
    // a rumble still playing stops with it
    vibrate(1, 0., 0.);
    PAD.with(|pad| pad.borrow_mut().take());
}

/// One wake: the sample's inputs, in the stream's order.
pub fn pump(cx: &mut App) {
    let Some(window) = PAD.with(|pad| pad.borrow().as_ref().map(|pad| pad.window)) else {
        return;
    };
    let _ = window.update(cx, |_, window, cx| {
        // a test window takes its script's input without the focus, but not
        // the machine's controllers: someone playing on this computer would
        // drive it (open the search, type, press buttons) from behind
        let active = input::input_active(window)
            && (window.is_window_active()
                || !crate::big_picture::dev::input_always_active()
                || controllers::dev::reads_pretend_controllers());
        let (inputs, events, repeats) = PAD.with(|pad| {
            pad.borrow_mut()
                .as_mut()
                .and_then(|pad| {
                    let inputs = controllers::with_hub(|hub| pad.stream.pump(hub, active))?;
                    Some((
                        inputs,
                        std::mem::take(&mut pad.stream.last_events),
                        std::mem::take(&mut pad.stream.last_direction_repeats),
                    ))
                })
                .unwrap_or_default()
        });
        // the diagnostics overlay's own listeners and its live readings
        if crate::big_picture::components::diagnostics::record_events(&events) {
            window.refresh();
        }
        let mut repeats = repeats.into_iter();
        for input in inputs {
            input::set_direction_repeats(
                matches!(input, hydra_gamepad::NavInput::Direction(_))
                    && repeats.next().unwrap_or(false),
            );
            if let Some(input) = NavInput::from_pad(input) {
                input::dispatch(input, window, cx);
            }
        }
        input::set_direction_repeats(false);
    });
}

/// Turns the controllers' input on or off; off at once (a blur, Alt /
/// Meta), the running repeats stop before the next pump.
pub fn set_input_enabled(enabled: bool) {
    PAD.with(|pad| {
        if let Some(pad) = pad.borrow_mut().as_mut() {
            pad.stream.set_input_enabled(enabled);
        }
    });
}

/// The active controller's left stick X, -1 (left) to 1.
pub fn left_stick_x() -> f64 {
    PAD.with(|pad| {
        pad.borrow().as_ref().map_or(0., |pad| {
            pad.stream
                .service
                .active_axis_value(hydra_gamepad::Axis::LeftStickX)
        })
    })
}

/// The active controller has PlayStation symbols on its buttons.
pub fn active_is_playstation() -> bool {
    PAD.with(|pad| {
        pad.borrow()
            .as_ref()
            .and_then(|pad| pad.stream.service.active_gamepad())
            .is_some_and(|pad| pad.layout == "PlayStation Controller")
    })
}

/// What the diagnostics overlay reads of the controllers.
#[derive(Default)]
pub struct PadDebug {
    pub active: Option<hydra_gamepad::GamepadInfo>,
    pub connected: Vec<hydra_gamepad::GamepadInfo>,
    /// Every connected controller's raw state, by its index.
    pub raw: Vec<(usize, hydra_gamepad::RawGamepad)>,
    /// The active controller's pressed buttons.
    pub pressed: Vec<hydra_gamepad::Button>,
    /// Left X / Y, right X / Y of the active controller.
    pub axes: [f64; 4],
    /// Left and right trigger values.
    pub triggers: [f64; 2],
}

pub fn debug() -> PadDebug {
    use hydra_gamepad::{Axis, Button};
    PAD.with(|pad| {
        let pad = pad.borrow();
        let Some(pad) = pad.as_ref() else {
            return PadDebug::default();
        };
        let service = &pad.stream.service;
        PadDebug {
            active: service.active_gamepad(),
            connected: service.connected_gamepads(),
            raw: controllers::with_hub(|hub| hub.gamepads().into_iter().collect())
                .unwrap_or_default(),
            pressed: Button::ALL
                .into_iter()
                .filter(|button| service.is_active_button_pressed(*button))
                .collect(),
            axes: [
                Axis::LeftStickX,
                Axis::LeftStickY,
                Axis::RightStickX,
                Axis::RightStickY,
            ]
            .map(|axis| service.active_axis_value(axis)),
            triggers: [Button::LeftTrigger, Button::RightTrigger]
                .map(|button| service.active_button_value(button)),
        }
    })
}

/// Rumbles the active controller, if any.
pub fn vibrate(duration_ms: u64, weak: f64, strong: f64) {
    PAD.with(|pad| {
        if let Some(pad) = pad.borrow().as_ref()
            && let Some(index) = pad.stream.service.active_gamepad_index()
        {
            controllers::with_hub(|hub| hub.vibrate(index, duration_ms, weak, strong));
        }
    });
}

/// A controller was used recently.
pub fn recently_active() -> bool {
    PAD.with(|pad| {
        pad.borrow().as_ref().is_some_and(|pad| {
            controllers::with_hub(|hub| pad.stream.was_gamepad_recently_active(hub))
                .unwrap_or(false)
        })
    })
}

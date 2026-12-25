//! The controllers (`hydra-gamepad`) wired to the navigation input: a
//! sampler thread while the window is open, woken onto the UI thread when a
//! sample changes or a repeat is due, its inputs dispatched as
//! [`super::input::NavInput`].

use std::cell::RefCell;

use gpui::{AnyWindowHandle, App};
use hydra_gamepad::{GamepadHub, NavInputStream};

use super::input::{self, NavInput};

struct Pad {
    hub: GamepadHub,
    stream: NavInputStream,
}

thread_local! {
    static PAD: RefCell<Option<Pad>> = const { RefCell::new(None) };
}

pub fn start(window: AnyWindowHandle) {
    stop();
    let hub = GamepadHub::start();
    hub.set_waker(move || crate::ui_thread::invoke(move |cx| pump(window, cx)));
    PAD.with(|pad| {
        *pad.borrow_mut() = Some(Pad {
            hub,
            stream: NavInputStream::new(),
        })
    });
}

/// The window closed: dropping the hub stops its thread and any rumble.
pub fn stop() {
    PAD.with(|pad| pad.borrow_mut().take());
}

/// One wake: the sample's inputs, in the stream's order.
fn pump(window: AnyWindowHandle, cx: &mut App) {
    let _ = window.update(cx, |_, window, cx| {
        // a test window takes its script's input without the focus, but not
        // the machine's controllers: someone playing on this computer would
        // drive it (open the search, type, press buttons) from behind
        let active = input::input_active(window)
            && (window.is_window_active() || !crate::big_picture::dev::input_always_active());
        let (inputs, events) = PAD.with(|pad| {
            pad.borrow_mut()
                .as_mut()
                .map(|pad| {
                    let inputs = pad.stream.pump(&pad.hub, active);
                    (inputs, std::mem::take(&mut pad.stream.last_events))
                })
                .unwrap_or_default()
        });
        // the diagnostics overlay's own listeners and its live readings
        if crate::big_picture::components::diagnostics::record_events(&events) {
            window.refresh();
        }
        for input in inputs {
            if let Some(input) = NavInput::from_pad(input) {
                input::dispatch(input, window, cx);
            }
        }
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
            raw: pad.hub.gamepads().into_iter().collect(),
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
            pad.hub.vibrate(index, duration_ms, weak, strong);
        }
    });
}

/// A controller was used recently.
pub fn recently_active() -> bool {
    PAD.with(|pad| {
        pad.borrow()
            .as_ref()
            .is_some_and(|pad| pad.stream.was_gamepad_recently_active(&pad.hub))
    })
}

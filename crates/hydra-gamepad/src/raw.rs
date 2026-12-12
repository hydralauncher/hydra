//! Controllers as plain data, modeled on the W3C Gamepad API and its
//! standard mapping. The backends build these the way Chromium does (see
//! `backend`), and everything above reads nothing else.

use std::collections::BTreeMap;

/// A button (the W3C `GamepadButton`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RawButton {
    pub pressed: bool,
    pub value: f64,
}

impl RawButton {
    pub fn digital(pressed: bool) -> Self {
        Self {
            pressed,
            value: if pressed { 1.0 } else { 0.0 },
        }
    }
}

/// One controller (the W3C `Gamepad`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RawGamepad {
    /// `Gamepad.id`, in Chromium's format: the layout detection and the
    /// echo filter parse it.
    pub id: String,
    /// `Gamepad.mapping`: `"standard"` or `""`. Only the diagnostics
    /// overlay shows it.
    pub mapping: &'static str,
    pub buttons: Vec<RawButton>,
    pub axes: Vec<f64>,
    /// `Gamepad.vibrationActuator` exists.
    pub can_vibrate: bool,
}

/// The connected controllers by slot; the slot is `Gamepad.index`.
pub type Gamepads = BTreeMap<usize, RawGamepad>;

/// Chromium's id for a controller its HID / evdev fetchers report:
/// `"%s (%sVendor: %04x Product: %04x)"`, with `STANDARD GAMEPAD ` when it
/// remapped the device to the standard layout.
pub fn chromium_id(name: &str, standard: bool, vendor: u16, product: u16) -> String {
    format!(
        "{} ({}Vendor: {:04x} Product: {:04x})",
        name,
        if standard { "STANDARD GAMEPAD " } else { "" },
        vendor,
        product
    )
}

/// Chromium's id for every XInput controller on Windows, whatever the
/// hardware (`xinput_data_fetcher_win.cc`).
pub const XINPUT_ID: &str = "Xbox 360 Controller (XInput STANDARD GAMEPAD)";

//! Controllers XInput does not drive on Windows (DualShock / DualSense over
//! HID, Switch Pro, generic pads), and every controller on Linux, through
//! gilrs (Windows.Gaming.Input on Windows, evdev on Linux, the SDL mapping
//! database on both).
//!
//! gilrs already knows which physical control is which, so the data is
//! rebuilt as Chromium reports a controller it has a mapping for: the W3C
//! standard order (17 buttons, 4 axes, Y pointing down) and the id
//! `<name> (STANDARD GAMEPAD Vendor: xxxx Product: xxxx)`.
//!
//! Differences from Chromium's own HID readers, by construction:
//! - no touchpad click (button 17 on a DualShock / DualSense in Chromium);
//! - no rumble (`can_vibrate` is false);
//! - Windows.Gaming.Input only reports while a window of this process has
//!   the focus. Big Picture ignores controller input without the focus
//!   anyway, but a console program sees nothing from these controllers.

#[cfg(target_os = "linux")]
use gilrs::MappingSource;
use gilrs::{Axis, Button, Gamepad, Gilrs, GilrsBuilder};

use super::{Backend, DeviceKey};
use crate::raw::{chromium_id, RawButton, RawGamepad};

/// Chromium's `kDefaultButtonPressedThreshold` for an analog button.
const BUTTON_PRESSED_THRESHOLD: f64 = 30.0 / 255.0;
const DPAD_PRESSED_THRESHOLD: f64 = 0.5;
#[cfg(target_os = "linux")]
const MICROSOFT_VENDOR_ID: u16 = 0x045e;

pub struct GilrsBackend {
    gilrs: Gilrs,
}

impl GilrsBackend {
    /// `None` when the platform's gamepad API is not available.
    pub fn new() -> Option<Self> {
        match GilrsBuilder::new().set_update_state(true).build() {
            Ok(gilrs) => Some(Self { gilrs }),
            Err(error) => {
                log::warn!("gamepad: gilrs is not available: {error}");
                None
            }
        }
    }
}

impl Backend for GilrsBackend {
    fn sample(&mut self, out: &mut Vec<(DeviceKey, RawGamepad)>) {
        // Draining the events is what updates the cached state.
        while self.gilrs.next_event().is_some() {}

        #[cfg(windows)]
        let xinput_reporting = out
            .iter()
            .any(|(key, _)| matches!(key, DeviceKey::XInput(_)));
        #[cfg(windows)]
        let xinput_devices = if xinput_reporting {
            xinput_hardware_ids()
        } else {
            Vec::new()
        };

        for (id, gamepad) in self.gilrs.gamepads() {
            if !gamepad.is_connected() {
                continue;
            }
            let vendor = gamepad.vendor_id().unwrap_or(0);
            let product = gamepad.product_id().unwrap_or(0);

            // The XInput backend already reports these, as Chromium's raw
            // input reader leaves XInput devices to its XInput reader.
            #[cfg(windows)]
            if xinput_reporting
                && (xinput_devices.contains(&(vendor, product))
                    || looks_like_xinput(gamepad.os_name()))
            {
                continue;
            }

            out.push((
                DeviceKey::Gilrs(usize::from(id)),
                standard_gamepad(&gamepad, vendor, product),
            ));
        }
    }

    fn rumble(&mut self, _key: DeviceKey, _weak: f64, _strong: f64) -> bool {
        false
    }
}

fn standard_gamepad(gamepad: &Gamepad<'_>, vendor: u16, product: u16) -> RawGamepad {
    let (west, north) = (Button::West, Button::North);
    #[cfg(target_os = "linux")]
    let (west, north) = if vendor == MICROSOFT_VENDOR_ID
        && gamepad.mapping_source() == MappingSource::Driver
        && gamepad.os_name().to_ascii_lowercase().contains("xbox")
    {
        (north, west)
    } else {
        (west, north)
    };
    let digital = |button: Button| RawButton::digital(gamepad.is_pressed(button));
    let trigger = |button: Button, axis: Axis| {
        let button_value = gamepad
            .button_data(button)
            .map(|data| f64::from(data.value()));
        let axis_value = if gamepad.button_code(button).is_none()
            && gamepad.axis_code(Axis::RightStickX).is_some()
            && gamepad.axis_code(Axis::RightStickY).is_some()
        {
            gamepad
                .axis_data(axis)
                .map(|data| (f64::from(data.value()) + 1.0) / 2.0)
        } else {
            None
        };
        let value = button_value.or(axis_value).unwrap_or(0.0).clamp(0.0, 1.0);
        // A trigger some drivers only report as a digital button.
        let value = if value == 0.0 && gamepad.is_pressed(button) {
            1.0
        } else {
            value
        };
        RawButton {
            pressed: value > BUTTON_PRESSED_THRESHOLD,
            value,
        }
    };
    let dpad = |button: Button, axis: Axis, positive: bool| {
        let axis_pressed = gamepad.axis_data(axis).is_some_and(|data| {
            let value = f64::from(data.value());
            if positive {
                value >= DPAD_PRESSED_THRESHOLD
            } else {
                value <= -DPAD_PRESSED_THRESHOLD
            }
        });
        RawButton::digital(gamepad.is_pressed(button) || axis_pressed)
    };
    let axis = |axis: Axis| f64::from(gamepad.value(axis)).clamp(-1.0, 1.0);

    RawGamepad {
        id: chromium_id(gamepad.os_name(), true, vendor, product),
        mapping: "standard",
        buttons: vec![
            digital(Button::South),
            digital(Button::East),
            digital(west),
            digital(north),
            digital(Button::LeftTrigger),
            digital(Button::RightTrigger),
            trigger(Button::LeftTrigger2, Axis::LeftZ),
            trigger(Button::RightTrigger2, Axis::RightZ),
            digital(Button::Select),
            digital(Button::Start),
            digital(Button::LeftThumb),
            digital(Button::RightThumb),
            dpad(Button::DPadUp, Axis::DPadY, true),
            dpad(Button::DPadDown, Axis::DPadY, false),
            dpad(Button::DPadLeft, Axis::DPadX, false),
            dpad(Button::DPadRight, Axis::DPadX, true),
            digital(Button::Mode),
        ],
        // gilrs points Y up; the Gamepad API points it down.
        axes: vec![
            axis(Axis::LeftStickX),
            -axis(Axis::LeftStickY),
            axis(Axis::RightStickX),
            -axis(Axis::RightStickY),
        ],
        can_vibrate: false,
    }
}

#[cfg(windows)]
fn looks_like_xinput(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.contains("xinput") || name.contains("xbox")
}

/// The vendor / product pairs of the HID devices XInput drives: their raw
/// input device name carries `IG_` (the test Chromium's
/// `RawInputDataFetcher` and SDL use).
#[cfg(windows)]
fn xinput_hardware_ids() -> Vec<(u16, u16)> {
    use windows_sys::Win32::UI::Input::{
        GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME,
        RIM_TYPEHID,
    };

    let entry_size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    // SAFETY: a null list asks for the count.
    if unsafe { GetRawInputDeviceList(std::ptr::null_mut(), &mut count, entry_size) } != 0
        || count == 0
    {
        return Vec::new();
    }
    let mut devices = vec![RAWINPUTDEVICELIST::default(); count as usize];
    // SAFETY: `devices` holds `count` entries of `entry_size` bytes.
    let filled = unsafe { GetRawInputDeviceList(devices.as_mut_ptr(), &mut count, entry_size) };
    if filled == u32::MAX {
        return Vec::new();
    }
    devices.truncate(filled as usize);

    let mut ids = Vec::new();
    for device in devices {
        if device.dwType != RIM_TYPEHID {
            continue;
        }
        let mut length = 0u32;
        // SAFETY: a null buffer asks for the name's length in characters.
        unsafe {
            GetRawInputDeviceInfoW(
                device.hDevice,
                RIDI_DEVICENAME,
                std::ptr::null_mut(),
                &mut length,
            )
        };
        if length == 0 {
            continue;
        }
        let mut name = vec![0u16; length as usize];
        // SAFETY: `name` holds `length` characters.
        let written = unsafe {
            GetRawInputDeviceInfoW(
                device.hDevice,
                RIDI_DEVICENAME,
                name.as_mut_ptr().cast(),
                &mut length,
            )
        };
        if written == u32::MAX {
            continue;
        }
        let name = String::from_utf16_lossy(&name).to_ascii_uppercase();
        if !name.contains("IG_") {
            continue;
        }
        if let Some(id) = hardware_id_from_device_name(&name) {
            ids.push(id);
        }
    }
    ids
}

/// `VID_045E&PID_028E` out of an upper-cased raw input device name.
#[cfg(windows)]
fn hardware_id_from_device_name(name: &str) -> Option<(u16, u16)> {
    let hex_after = |marker: &str| {
        let start = name.find(marker)? + marker.len();
        u16::from_str_radix(name.get(start..start + 4)?, 16).ok()
    };
    Some((hex_after("VID_")?, hex_after("PID_")?))
}

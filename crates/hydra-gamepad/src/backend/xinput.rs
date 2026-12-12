//! XInput controllers, as [`RawGamepad`]s:
//!
//! - id `Xbox 360 Controller (XInput STANDARD GAMEPAD)`, mapping `standard`;
//! - buttons A, B, X, Y, LB, RB, LT, RT, Back, Start, LS, RS, D-pad up /
//!   down / left / right, Guide. The triggers are analog (`value` = byte /
//!   255) and pressed from XInput's trigger threshold (30); Guide comes from
//!   the unnamed `XInputGetStateEx` export (ordinal 100);
//! - axes left X, left Y, right X, right Y in -1..1 with Y pointing down.
//!
//! No dead zone is applied here: the service has its own.

use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::XboxController::{
    XInputGetState, XInputSetState, XINPUT_GAMEPAD, XINPUT_STATE, XINPUT_VIBRATION,
};

use super::{Backend, DeviceKey};
use crate::raw::{RawButton, RawGamepad, XINPUT_ID};

const XUSER_MAX_COUNT: u32 = 4;
const ERROR_SUCCESS: u32 = 0;

const XINPUT_GAMEPAD_DPAD_UP: u16 = 0x0001;
const XINPUT_GAMEPAD_DPAD_DOWN: u16 = 0x0002;
const XINPUT_GAMEPAD_DPAD_LEFT: u16 = 0x0004;
const XINPUT_GAMEPAD_DPAD_RIGHT: u16 = 0x0008;
const XINPUT_GAMEPAD_START: u16 = 0x0010;
const XINPUT_GAMEPAD_BACK: u16 = 0x0020;
const XINPUT_GAMEPAD_LEFT_THUMB: u16 = 0x0040;
const XINPUT_GAMEPAD_RIGHT_THUMB: u16 = 0x0080;
const XINPUT_GAMEPAD_LEFT_SHOULDER: u16 = 0x0100;
const XINPUT_GAMEPAD_RIGHT_SHOULDER: u16 = 0x0200;
/// Only reported by `XInputGetStateEx`.
const XINPUT_GAMEPAD_GUIDE: u16 = 0x0400;
const XINPUT_GAMEPAD_A: u16 = 0x1000;
const XINPUT_GAMEPAD_B: u16 = 0x2000;
const XINPUT_GAMEPAD_X: u16 = 0x4000;
const XINPUT_GAMEPAD_Y: u16 = 0x8000;
const XINPUT_GAMEPAD_TRIGGER_THRESHOLD: u8 = 30;

/// An empty slot costs a device enumeration inside XInput, so those are
/// only looked at this often.
const EMPTY_SLOT_PERIOD: Duration = Duration::from_millis(1000);

type GetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;

pub struct XInputBackend {
    get_state: GetState,
    connected: [bool; XUSER_MAX_COUNT as usize],
    next_empty_check: [Option<Instant>; XUSER_MAX_COUNT as usize],
}

impl Default for XInputBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl XInputBackend {
    pub fn new() -> Self {
        Self {
            get_state: get_state_ex().unwrap_or(XInputGetState),
            connected: [false; XUSER_MAX_COUNT as usize],
            next_empty_check: [None; XUSER_MAX_COUNT as usize],
        }
    }
}

/// `XInputGetStateEx`, the same call as `XInputGetState` that also reports
/// the Guide button. It has no name, only ordinal 100 in xinput1_4.dll (and
/// 1_3).
fn get_state_ex() -> Option<GetState> {
    let name: Vec<u16> = "xinput1_4.dll\0".encode_utf16().collect();
    // SAFETY: a null-terminated wide string; a system DLL already mapped
    // into the process by the static import of `XInputGetState`.
    let module = unsafe { LoadLibraryW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    // SAFETY: an ordinal is passed as a pointer whose value is the ordinal.
    let address = unsafe { GetProcAddress(module, 100 as *const u8) }?;
    // SAFETY: ordinal 100 has `XInputGetState`'s signature.
    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(address) })
}

impl Backend for XInputBackend {
    fn sample(&mut self, out: &mut Vec<(DeviceKey, RawGamepad)>) {
        let now = Instant::now();
        for user in 0..XUSER_MAX_COUNT {
            let slot = user as usize;
            if !self.connected[slot] && self.next_empty_check[slot].is_some_and(|at| now < at) {
                continue;
            }

            let mut state = XINPUT_STATE::default();
            // SAFETY: a valid user index and a valid out pointer.
            let result = unsafe { (self.get_state)(user, &mut state) };
            if result != ERROR_SUCCESS {
                self.connected[slot] = false;
                self.next_empty_check[slot] = Some(now + EMPTY_SLOT_PERIOD);
                continue;
            }

            self.connected[slot] = true;
            out.push((DeviceKey::XInput(user), gamepad_from_state(&state.Gamepad)));
        }
    }

    fn rumble(&mut self, key: DeviceKey, weak: f64, strong: f64) -> bool {
        let DeviceKey::XInput(user) = key else {
            return false;
        };
        // Dual rumble: the strong (low frequency) magnitude drives the left
        // motor, the weak one the right motor.
        let vibration = XINPUT_VIBRATION {
            wLeftMotorSpeed: motor_speed(strong),
            wRightMotorSpeed: motor_speed(weak),
        };
        // SAFETY: a valid user index and a valid pointer.
        unsafe { XInputSetState(user, &vibration) == ERROR_SUCCESS }
    }
}

fn motor_speed(magnitude: f64) -> u16 {
    (magnitude.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// An XInput stick axis in -1..1.
fn normalize_axis(value: i16) -> f64 {
    ((f64::from(value) + 32768.0) / 32767.5) - 1.0
}

/// One `XINPUT_GAMEPAD` as a [`RawGamepad`].
pub fn gamepad_from_state(pad: &XINPUT_GAMEPAD) -> RawGamepad {
    let digital = |mask: u16| RawButton::digital(pad.wButtons & mask != 0);
    let trigger = |value: u8| RawButton {
        pressed: value >= XINPUT_GAMEPAD_TRIGGER_THRESHOLD,
        value: f64::from(value) / 255.0,
    };

    RawGamepad {
        id: XINPUT_ID.to_owned(),
        mapping: "standard",
        buttons: vec![
            digital(XINPUT_GAMEPAD_A),
            digital(XINPUT_GAMEPAD_B),
            digital(XINPUT_GAMEPAD_X),
            digital(XINPUT_GAMEPAD_Y),
            digital(XINPUT_GAMEPAD_LEFT_SHOULDER),
            digital(XINPUT_GAMEPAD_RIGHT_SHOULDER),
            trigger(pad.bLeftTrigger),
            trigger(pad.bRightTrigger),
            digital(XINPUT_GAMEPAD_BACK),
            digital(XINPUT_GAMEPAD_START),
            digital(XINPUT_GAMEPAD_LEFT_THUMB),
            digital(XINPUT_GAMEPAD_RIGHT_THUMB),
            digital(XINPUT_GAMEPAD_DPAD_UP),
            digital(XINPUT_GAMEPAD_DPAD_DOWN),
            digital(XINPUT_GAMEPAD_DPAD_LEFT),
            digital(XINPUT_GAMEPAD_DPAD_RIGHT),
            digital(XINPUT_GAMEPAD_GUIDE),
        ],
        axes: vec![
            normalize_axis(pad.sThumbLX),
            -normalize_axis(pad.sThumbLY),
            normalize_axis(pad.sThumbRX),
            -normalize_axis(pad.sThumbRY),
        ],
        can_vibrate: true,
    }
}

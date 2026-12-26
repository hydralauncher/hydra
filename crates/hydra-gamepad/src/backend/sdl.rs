use std::collections::{BTreeMap, HashSet};
use std::ffi::CStr;
use std::ops::Range;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use sdl3_sys::error::SDL_GetError;
use sdl3_sys::gamepad::*;
use sdl3_sys::hints::{
    SDL_SetHint, SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, SDL_HINT_JOYSTICK_ENHANCED_REPORTS,
    SDL_HINT_JOYSTICK_HIDAPI_PS5_PLAYER_LED, SDL_HINT_JOYSTICK_HIDAPI_SWITCH_PLAYER_LED,
    SDL_HINT_JOYSTICK_WGI, SDL_HINT_TIMER_RESOLUTION,
};
use sdl3_sys::init::{SDL_InitSubSystem, SDL_QuitSubSystem, SDL_INIT_GAMEPAD};
use sdl3_sys::joystick::*;
use sdl3_sys::properties::SDL_GetBooleanProperty;
use sdl3_sys::stdinc::SDL_free;

use super::{Backend, DeviceKey};
use crate::raw::{chromium_id, RawButton, RawGamepad};

const DEVICE_SCAN_INTERVAL: Duration = Duration::from_millis(250);
const HINT_ENABLED: &CStr = c"1";
const HINT_DISABLED: &CStr = c"0";
const UNNAMED_CONTROLLER: &str = "Controller";
const RUMBLE_UNTIL_STOPPED_MS: u32 = u32::MAX;

const STANDARD_BUTTON_COUNT: usize = 17;
const STANDARD_AXIS_COUNT: usize = 4;
const STANDARD_DPAD_SLOTS: Range<usize> = 12..16;
const TRIGGER_PRESSED_THRESHOLD: f64 = 30.0 / 255.0;

const FALLBACK_MIN_BUTTONS: usize = 2;
const FALLBACK_MIN_STICK_AXES: i32 = 2;
const FALLBACK_HAT: i32 = 0;
const FALLBACK_STICK_AXES: [i32; 2] = [0, 1];
const FALLBACK_STICK_CENTERED_THRESHOLD: f64 = 0.25;

pub struct SdlBackend {
    devices: BTreeMap<u32, Device>,
    rejected: HashSet<u32>,
    next_scan: Instant,
}

impl SdlBackend {
    pub fn new() -> Option<Self> {
        unsafe {
            SDL_SetHint(
                SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS,
                HINT_ENABLED.as_ptr(),
            );
            SDL_SetHint(SDL_HINT_JOYSTICK_WGI, HINT_ENABLED.as_ptr());
            for hint in [
                SDL_HINT_JOYSTICK_ENHANCED_REPORTS,
                SDL_HINT_JOYSTICK_HIDAPI_PS5_PLAYER_LED,
                SDL_HINT_JOYSTICK_HIDAPI_SWITCH_PLAYER_LED,
            ] {
                SDL_SetHint(hint, HINT_DISABLED.as_ptr());
            }
            if !SDL_InitSubSystem(SDL_INIT_GAMEPAD) {
                let error = CStr::from_ptr(SDL_GetError()).to_string_lossy();
                log::warn!("gamepad: SDL initialization failed: {error}");
                return None;
            }
            SDL_SetJoystickEventsEnabled(false);
            SDL_SetGamepadEventsEnabled(false);
        }

        Some(Self {
            devices: BTreeMap::new(),
            rejected: HashSet::new(),
            next_scan: Instant::now(),
        })
    }

    fn scan(&mut self) {
        let mut count = 0;
        let ids = unsafe { SDL_GetJoysticks(&mut count) };
        if ids.is_null() {
            return;
        }
        let connected = unsafe { std::slice::from_raw_parts(ids, count as usize) };
        self.devices
            .retain(|id, _| connected.contains(&SDL_JoystickID(*id)));
        self.rejected
            .retain(|id| connected.contains(&SDL_JoystickID(*id)));
        for &id in connected {
            if self.rejected.contains(&id.0) {
                continue;
            }
            if let std::collections::btree_map::Entry::Vacant(entry) = self.devices.entry(id.0) {
                match Device::open(id) {
                    Some(device) => {
                        entry.insert(device);
                    }
                    None => {
                        self.rejected.insert(id.0);
                    }
                }
            }
        }
        unsafe { SDL_free(ids.cast()) };
    }
}

impl Backend for SdlBackend {
    fn sample(&mut self, out: &mut Vec<(DeviceKey, RawGamepad)>) {
        unsafe { SDL_UpdateJoysticks() };
        let now = Instant::now();
        if now >= self.next_scan {
            self.scan();
            self.next_scan = now + DEVICE_SCAN_INTERVAL;
        }
        self.devices.retain(|_, device| device.connected());
        out.extend(
            self.devices
                .iter_mut()
                .map(|(&id, device)| (DeviceKey::Sdl(id), device.sample())),
        );
    }

    fn rumble(&mut self, key: DeviceKey, weak: f64, strong: f64) -> bool {
        let DeviceKey::Sdl(id) = key else {
            return false;
        };
        self.devices.get(&id).is_some_and(|device| {
            let low = (strong * f64::from(u16::MAX)).round() as u16;
            let high = (weak * f64::from(u16::MAX)).round() as u16;
            unsafe {
                SDL_RumbleJoystick(device.joystick.as_ptr(), low, high, RUMBLE_UNTIL_STOPPED_MS)
            }
        })
    }

    fn set_background(&mut self, background: bool) {
        set_fine_timer(!background);
    }
}

/// SDL asks Windows for a 1 ms system timer while it runs.
fn set_fine_timer(fine: bool) {
    let hint = if fine { HINT_ENABLED } else { HINT_DISABLED };
    unsafe { SDL_SetHint(SDL_HINT_TIMER_RESOLUTION, hint.as_ptr()) };
}

impl Drop for SdlBackend {
    fn drop(&mut self) {
        self.devices.clear();
        unsafe { SDL_QuitSubSystem(SDL_INIT_GAMEPAD) };
    }
}

struct Device {
    joystick: NonNull<SDL_Joystick>,
    gamepad: Option<NonNull<SDL_Gamepad>>,
    id: String,
    fallback: Option<Fallback>,
    can_vibrate: bool,
}

struct Fallback {
    face_buttons: usize,
    has_stick: bool,
    has_hat: bool,
    stick_centered: bool,
}

impl Device {
    fn open(id: SDL_JoystickID) -> Option<Self> {
        let joystick = NonNull::new(unsafe { SDL_OpenJoystick(id) })?;
        let ptr = joystick.as_ptr();
        let gamepad = NonNull::new(unsafe { SDL_OpenGamepad(id) });
        let fallback = Fallback::for_joystick(ptr, gamepad);
        if gamepad.is_none() && fallback.is_none() {
            unsafe { SDL_CloseJoystick(ptr) };
            return None;
        }

        let name = unsafe { SDL_GetJoystickName(ptr) };
        let name = if name.is_null() {
            UNNAMED_CONTROLLER.into()
        } else {
            unsafe { CStr::from_ptr(name) }.to_string_lossy()
        };
        let (vendor, product, can_vibrate) = unsafe {
            (
                SDL_GetJoystickVendor(ptr),
                SDL_GetJoystickProduct(ptr),
                SDL_GetBooleanProperty(
                    SDL_GetJoystickProperties(ptr),
                    SDL_PROP_JOYSTICK_CAP_RUMBLE_BOOLEAN,
                    false,
                ),
            )
        };
        Some(Self {
            joystick,
            gamepad,
            id: chromium_id(&name, gamepad.is_some(), vendor, product),
            fallback,
            can_vibrate,
        })
    }

    fn connected(&self) -> bool {
        unsafe { SDL_JoystickConnected(self.joystick.as_ptr()) }
    }

    fn sample(&mut self) -> RawGamepad {
        let mut state = RawGamepad {
            id: self.id.clone(),
            mapping: if self.gamepad.is_some() {
                "standard"
            } else {
                ""
            },
            buttons: vec![RawButton::default(); STANDARD_BUTTON_COUNT],
            axes: vec![0.0; STANDARD_AXIS_COUNT],
            can_vibrate: self.can_vibrate,
        };

        if let Some(pad) = self.gamepad {
            sample_gamepad(pad.as_ptr(), &mut state);
        }
        if let Some(fallback) = &mut self.fallback {
            fallback.sample(self.joystick.as_ptr(), &mut state);
        }
        state
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            if let Some(pad) = self.gamepad {
                SDL_CloseGamepad(pad.as_ptr());
            }
            SDL_CloseJoystick(self.joystick.as_ptr());
        }
    }
}

impl Fallback {
    fn for_joystick(
        joystick: *mut SDL_Joystick,
        gamepad: Option<NonNull<SDL_Gamepad>>,
    ) -> Option<Self> {
        if gamepad.is_some_and(|pad| unsafe {
            let pad = pad.as_ptr();
            DPAD_BUTTONS
                .into_iter()
                .all(|button| SDL_GamepadHasButton(pad, button))
                || (SDL_GamepadHasAxis(pad, SDL_GAMEPAD_AXIS_LEFTX)
                    && SDL_GamepadHasAxis(pad, SDL_GAMEPAD_AXIS_LEFTY))
        }) {
            return None;
        }
        let kind = unsafe { SDL_GetJoystickType(joystick) };
        if !matches!(
            kind,
            SDL_JOYSTICK_TYPE_UNKNOWN
                | SDL_JOYSTICK_TYPE_GAMEPAD
                | SDL_JOYSTICK_TYPE_ARCADE_PAD
                | SDL_JOYSTICK_TYPE_ARCADE_STICK
        ) {
            return None;
        }
        let buttons = unsafe { SDL_GetNumJoystickButtons(joystick) }.max(0) as usize;
        let has_hat = unsafe { SDL_GetNumJoystickHats(joystick) } > FALLBACK_HAT;
        let has_stick =
            !has_hat && unsafe { SDL_GetNumJoystickAxes(joystick) } >= FALLBACK_MIN_STICK_AXES;
        let usable =
            (gamepad.is_some() || buttons >= FALLBACK_MIN_BUTTONS) && (has_stick || has_hat);
        usable.then_some(Self {
            face_buttons: if gamepad.is_some() {
                0
            } else {
                buttons.min(FACE_BUTTONS.len())
            },
            has_stick,
            has_hat,
            stick_centered: false,
        })
    }

    fn sample(&mut self, joystick: *mut SDL_Joystick, state: &mut RawGamepad) {
        for (index, button) in state.buttons[..self.face_buttons].iter_mut().enumerate() {
            *button = RawButton::digital(unsafe { SDL_GetJoystickButton(joystick, index as i32) });
        }
        if self.has_hat {
            let hat = unsafe { SDL_GetJoystickHat(joystick, FALLBACK_HAT) };
            for (button, direction) in state.buttons[STANDARD_DPAD_SLOTS].iter_mut().zip([
                SDL_HAT_UP,
                SDL_HAT_DOWN,
                SDL_HAT_LEFT,
                SDL_HAT_RIGHT,
            ]) {
                *button = RawButton::digital(button.pressed || hat & direction != 0);
            }
        }
        if self.has_stick {
            let axes = FALLBACK_STICK_AXES
                .map(|index| normalize_axis(unsafe { SDL_GetJoystickAxis(joystick, index) }));
            self.stick_centered |= axes
                .iter()
                .all(|value| value.abs() <= FALLBACK_STICK_CENTERED_THRESHOLD);
            if self.stick_centered {
                state.axes[..axes.len()].copy_from_slice(&axes);
            }
        }
    }
}

const FACE_BUTTONS: [SDL_GamepadButton; 4] = [
    SDL_GAMEPAD_BUTTON_SOUTH,
    SDL_GAMEPAD_BUTTON_EAST,
    SDL_GAMEPAD_BUTTON_WEST,
    SDL_GAMEPAD_BUTTON_NORTH,
];
const SHOULDER_BUTTONS: [SDL_GamepadButton; 2] = [
    SDL_GAMEPAD_BUTTON_LEFT_SHOULDER,
    SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER,
];
const TRIGGER_AXES: [SDL_GamepadAxis; 2] = [
    SDL_GAMEPAD_AXIS_LEFT_TRIGGER,
    SDL_GAMEPAD_AXIS_RIGHT_TRIGGER,
];
const CENTER_AND_STICK_BUTTONS: [SDL_GamepadButton; 4] = [
    SDL_GAMEPAD_BUTTON_BACK,
    SDL_GAMEPAD_BUTTON_START,
    SDL_GAMEPAD_BUTTON_LEFT_STICK,
    SDL_GAMEPAD_BUTTON_RIGHT_STICK,
];
const DPAD_BUTTONS: [SDL_GamepadButton; 4] = [
    SDL_GAMEPAD_BUTTON_DPAD_UP,
    SDL_GAMEPAD_BUTTON_DPAD_DOWN,
    SDL_GAMEPAD_BUTTON_DPAD_LEFT,
    SDL_GAMEPAD_BUTTON_DPAD_RIGHT,
];
const STICK_AXES: [SDL_GamepadAxis; STANDARD_AXIS_COUNT] = [
    SDL_GAMEPAD_AXIS_LEFTX,
    SDL_GAMEPAD_AXIS_LEFTY,
    SDL_GAMEPAD_AXIS_RIGHTX,
    SDL_GAMEPAD_AXIS_RIGHTY,
];

fn sample_gamepad(pad: *mut SDL_Gamepad, state: &mut RawGamepad) {
    let digital = |button| RawButton::digital(unsafe { SDL_GetGamepadButton(pad, button) });
    let (front_buttons, rest) = state
        .buttons
        .split_at_mut(FACE_BUTTONS.len() + SHOULDER_BUTTONS.len());
    let (trigger_buttons, back_buttons) = rest.split_at_mut(TRIGGER_AXES.len());
    for (slot, button) in front_buttons
        .iter_mut()
        .zip(FACE_BUTTONS.into_iter().chain(SHOULDER_BUTTONS))
    {
        *slot = digital(button);
    }
    for (slot, axis) in trigger_buttons.iter_mut().zip(TRIGGER_AXES) {
        let value =
            f64::from(unsafe { SDL_GetGamepadAxis(pad, axis) }.max(0)) / f64::from(i16::MAX);
        *slot = RawButton {
            pressed: value >= TRIGGER_PRESSED_THRESHOLD,
            value,
        };
    }
    for (slot, button) in back_buttons.iter_mut().zip(
        CENTER_AND_STICK_BUTTONS
            .into_iter()
            .chain(DPAD_BUTTONS)
            .chain([SDL_GAMEPAD_BUTTON_GUIDE]),
    ) {
        *slot = digital(button);
    }
    if unsafe { SDL_GamepadHasButton(pad, SDL_GAMEPAD_BUTTON_TOUCHPAD) } {
        state.buttons.push(digital(SDL_GAMEPAD_BUTTON_TOUCHPAD));
    }
    for (slot, axis) in state.axes.iter_mut().zip(STICK_AXES) {
        *slot = normalize_axis(unsafe { SDL_GetGamepadAxis(pad, axis) });
    }
}

fn normalize_axis(value: i16) -> f64 {
    (f64::from(value) / f64::from(i16::MAX)).max(-1.0)
}

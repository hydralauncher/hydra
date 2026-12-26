//! Pretend controllers and surroundings for a test run (test mode only), so
//! a script drives the Guide button and the offer without the computer's own
//! controllers, a game or the focus.
//!
//! With `HYDRA_DEV_CONTROLLERS=1`, both scripts (`HYDRA_MAIN_SCRIPT`,
//! `HYDRA_BP_SCRIPT`) take:
//! - `controller connect <xbox|ps|steam> [key]`, `controller disconnect [key]`
//! - `controller press <button> [key]`, `controller +<button>` and
//!   `controller -<button>`: `guide`, `a`, `b`, `up`, `down`
//! - `around <name>=<value> ..`: `hydra=front|behind|minimized|tray`,
//!   `bp=front|behind`, `game=0|1`, `full=0|1|unknown`, `steam=0|1`,
//!   `busy=0|1`; what isn't named keeps its value

use std::cell::RefCell;
use std::sync::Mutex;

use gpui::App;
use hydra_gamepad::backend::{Backend, DeviceKey};
use hydra_gamepad::{GamepadHub, Pace, RawButton, RawGamepad};

use super::rules::{BigPicture, Hydra, MainWindow, Situation};

/// How long a scripted press lasts.
const PRESS_MS: u64 = 120;

static PADS: Mutex<Vec<(u64, RawGamepad)>> = Mutex::new(Vec::new());
static STEAM: Mutex<bool> = Mutex::new(false);

#[derive(Clone, Copy)]
struct Around {
    hydra: Hydra,
    big_picture: Option<BigPicture>,
    game: bool,
    full_screen: Option<bool>,
    busy: Option<bool>,
}

thread_local! {
    static AROUND: RefCell<Around> = const {
        RefCell::new(Around {
            hydra: Hydra::InFront,
            big_picture: None,
            game: false,
            full_screen: Some(false),
            busy: None,
        })
    };
}

fn on() -> bool {
    hydra_core::test_mode::account_writes_blocked()
        && std::env::var_os("HYDRA_DEV_CONTROLLERS").is_some()
}

struct Pretend;

impl Backend for Pretend {
    fn sample(&mut self, out: &mut Vec<(DeviceKey, RawGamepad)>) {
        out.extend(
            PADS.lock()
                .unwrap()
                .iter()
                .map(|(key, pad)| (DeviceKey::Other(*key), pad.clone())),
        );
    }

    fn rumble(&mut self, _: DeviceKey, _: f64, _: f64) -> bool {
        false
    }
}

pub(super) fn hub(pace: Pace) -> Option<GamepadHub> {
    on().then(|| GamepadHub::start_with(pace, || vec![Box::new(Pretend)]))
}

pub(super) fn situation(real: Situation) -> Situation {
    if !on() {
        return real;
    }
    let around = AROUND.with(|a| *a.borrow());
    Situation {
        hydra: around.hydra,
        big_picture: match real.big_picture {
            BigPicture::Closed => BigPicture::Closed,
            _ => around.big_picture.unwrap_or(BigPicture::InFront),
        },
        game: around.game,
        full_screen: around.full_screen,
        steam: false,
    }
}

pub(super) fn main_window(real: MainWindow) -> MainWindow {
    if !on() {
        return real;
    }
    let around = AROUND.with(|a| *a.borrow());
    MainWindow {
        in_front: around.hydra == Hydra::InFront,
        game: around.game,
        busy: around.busy.unwrap_or(real.busy),
        ..real
    }
}

pub(super) fn steam() -> Option<bool> {
    on().then(|| *STEAM.lock().unwrap())
}

/// The pretend game runs; None outside a pretend run.
pub fn game() -> Option<bool> {
    on().then(|| AROUND.with(|a| a.borrow().game))
}

/// Whether a window that never has the focus reads the pretend controllers.
pub fn reads_pretend_controllers() -> bool {
    on()
}

/// A script's `controller` and `around` commands; false for any other.
pub async fn run(name: &str, arg: &str, cx: &mut gpui::AsyncApp) -> bool {
    if !matches!(name, "controller" | "around") {
        return false;
    }
    if !on() {
        eprintln!("script: {name} needs HYDRA_DEV_CONTROLLERS=1 in test mode");
        return true;
    }
    let words: Vec<&str> = arg.split_whitespace().collect();
    if name == "around" {
        cx.update(|cx| around(&words, cx));
        return true;
    }
    let key = |at: usize| words.get(at).and_then(|k| k.parse().ok()).unwrap_or(1);
    match words[..] {
        ["connect", kind, ..] => PADS.lock().unwrap().push((key(2), pad(kind))),
        ["disconnect", ..] => PADS.lock().unwrap().retain(|(pad, _)| *pad != key(1)),
        ["press", button, ..] => {
            set(button, true, key(2));
            cx.background_executor()
                .timer(std::time::Duration::from_millis(PRESS_MS))
                .await;
            set(button, false, key(2));
        }
        [button, ..] if button.starts_with(['+', '-']) => {
            set(&button[1..], button.starts_with('+'), key(1));
        }
        _ => eprintln!("script: controller {arg:?}: unknown"),
    }
    true
}

fn pad(kind: &str) -> RawGamepad {
    let id = match kind {
        "ps" => "DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)",
        "steam" => "Steam Virtual Gamepad (STANDARD GAMEPAD Vendor: 28de Product: 11ff)",
        _ => "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b12)",
    };
    RawGamepad {
        id: id.into(),
        mapping: "standard",
        buttons: vec![RawButton::default(); 17],
        axes: vec![0.; 4],
        can_vibrate: false,
    }
}

fn set(button: &str, pressed: bool, key: u64) {
    let index = match button {
        "a" => 0,
        "b" => 1,
        "up" => 12,
        "down" => 13,
        "guide" => 16,
        other => return eprintln!("script: controller button {other:?}: unknown"),
    };
    for (pad, state) in PADS.lock().unwrap().iter_mut() {
        if *pad == key {
            state.buttons[index] = RawButton::digital(pressed);
        }
    }
}

fn around(words: &[&str], cx: &mut App) {
    for word in words {
        let (name, value) = word.split_once('=').unwrap_or((word, "1"));
        AROUND.with(|a| {
            let mut a = a.borrow_mut();
            match name {
                "hydra" => {
                    a.hydra = match value {
                        "front" => Hydra::InFront,
                        "minimized" => Hydra::Minimized,
                        "tray" => Hydra::Tray,
                        _ => Hydra::Behind,
                    }
                }
                "bp" => {
                    a.big_picture = Some(if value == "behind" {
                        BigPicture::Behind
                    } else {
                        BigPicture::InFront
                    })
                }
                "game" => a.game = value == "1",
                "full" => {
                    a.full_screen = match value {
                        "0" => Some(false),
                        "1" => Some(true),
                        _ => None,
                    }
                }
                "busy" => a.busy = Some(value == "1"),
                "steam" => *STEAM.lock().unwrap() = value == "1",
                other => eprintln!("script: around {other:?}: unknown"),
            }
        });
    }
    // what the real app hears about the window and the games
    super::offer::check(cx);
    super::refresh(cx);
}

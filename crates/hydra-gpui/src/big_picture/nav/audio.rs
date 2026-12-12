//! The navigation cues, at 0.25 volume, on only while
//! `bigPictureSoundsEnabled` (default on) and the input mode is gamepad
//! (`app.rs`).

use std::cell::Cell;
use std::sync::{Arc, OnceLock};

use hydra_media::wav;

/// A navigation sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Back,
    Launch,
    Scroll,
    Select,
}

/// The cues' volume.
const VOLUME: f32 = 0.25;

macro_rules! sound {
    ($name:literal) => {
        include_bytes!(concat!("../../../../../assets/big-picture/audio/", $name))
    };
}

static BACK: &[u8] = sound!("Back sound effect.wav");
static LAUNCH: &[u8] = sound!("Launch Sound.wav");
static SCROLL: &[u8] = sound!("Scroll Sound.wav");
static SELECT: &[u8] = sound!("Select Sound.wav");

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(true) };
    /// Cues played since the last `take_played` (the test script's log).
    static PLAYED: std::cell::RefCell<Vec<Cue>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Turns the cues on or off. A cue that is playing isn't cut short.
pub fn set_enabled(enabled: bool) {
    ENABLED.with(|e| e.set(enabled));
}

fn clip(cue: Cue) -> Option<Arc<wav::Clip>> {
    static CLIPS: OnceLock<[Option<Arc<wav::Clip>>; 4]> = OnceLock::new();
    let clips = CLIPS.get_or_init(|| {
        [BACK, LAUNCH, SCROLL, SELECT].map(|bytes| wav::decode_wav(bytes).map(Arc::new))
    });
    clips[match cue {
        Cue::Back => 0,
        Cue::Launch => 1,
        Cue::Scroll => 2,
        Cue::Select => 3,
    }]
    .clone()
}

/// Plays `cue` while the cues are on.
pub fn play(cue: Cue) {
    if !ENABLED.with(Cell::get) {
        return;
    }
    PLAYED.with(|p| p.borrow_mut().push(cue));
    // a hidden test window makes no sound
    if super::super::dev::hidden() {
        return;
    }
    if let Some(clip) = clip(cue) {
        wav::play(clip, VOLUME);
    }
}

/// The cues played since the last call (the test script's `dump`).
pub fn take_played() -> Vec<Cue> {
    PLAYED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

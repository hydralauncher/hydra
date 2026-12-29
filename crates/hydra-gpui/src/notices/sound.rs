use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hydra_media::sound::{self, Held, Sound};
use serde_json::Value;

use super::model::{Kind, Notice, Tier};

macro_rules! bank {
    ($set:literal: $($cue:literal),+ $(,)?) => {
        &[$((
            $cue,
            include_bytes!(concat!(
                "../../../../assets/notices/sounds/",
                $set,
                "/",
                $cue,
                ".ogg"
            )) as &[u8],
        )),+]
    };
}

macro_rules! notice_bank {
    ($set:literal) => {
        bank!($set: "common", "rare", "ultra", "platinum", "out-regular", "out-rare", "out-ultra",
            "out-platinum", "message", "missed", "support", "request", "playing", "download",
            "extracted", "update", "error", "screenshot", "uploading", "uploaded", "rankup",
            "lead")
    };
}

type Bank = &'static [(&'static str, &'static [u8])];

static BRONZE: Bank = notice_bank!("bronze");
static GLASS: Bank = notice_bank!("glass");
static HARP: Bank = notice_bank!("harp");
static CLASSICS: Bank = bank!("classics": "c-common", "c-rare", "c-ultra", "c-platinum",
    "c-out-regular", "c-out-rare", "c-out-ultra", "c-out-platinum");

const GAIN: f32 = 1.8;
const FADE: Duration = Duration::from_millis(250);
const IDLE_RELEASE: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq)]
enum Source {
    Cue(&'static [u8]),
    Theme(PathBuf),
}

struct Playing {
    turn: u64,
    held: Option<Held>,
}

struct Cache {
    used: u64,
    sounds: Vec<(Source, Sound)>,
}

static PLAYING: Mutex<Playing> = Mutex::new(Playing {
    turn: 0,
    held: None,
});
static CACHE: Mutex<Cache> = Mutex::new(Cache {
    used: 0,
    sounds: Vec::new(),
});

pub fn play(notice: &Notice) {
    if notice.silent {
        return;
    }
    let theme = theme_sound(notice);
    let set = notice_set(notice);
    start(set, entrance(notice), theme);
}

pub fn play_exit(notice: &Notice) {
    if notice.silent || theme_sound(notice).is_some() {
        return;
    }
    start(notice_set(notice), exit(notice), None);
}

pub fn preview(set: &str) {
    start(chosen_set(set), "common", None);
}

fn is_achievement(kind: Kind) -> bool {
    matches!(kind, Kind::Achievement | Kind::Several | Kind::Across)
}

fn theme_sound(notice: &Notice) -> Option<PathBuf> {
    is_achievement(notice.kind)
        .then(crate::custom_theme::achievement_sound)
        .flatten()
}

fn chosen_set(set: &str) -> Bank {
    match set {
        "bronze" => BRONZE,
        "harp" => HARP,
        _ => GLASS,
    }
}

fn notice_set(notice: &Notice) -> Bank {
    if notice.classic && is_achievement(notice.kind) {
        return CLASSICS;
    }
    let preferences = crate::services::prefs::get();
    chosen_set(
        preferences
            .get("notificationSoundSet")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    )
}

fn entrance(notice: &Notice) -> &'static str {
    match notice.kind {
        Kind::Achievement => match notice.tier {
            Tier::Platinum => "platinum",
            Tier::Ultra => "ultra",
            Tier::Rare => "rare",
            Tier::Common if notice.hidden => "rare",
            Tier::Common => "common",
        },
        Kind::Several | Kind::Across => "common",
        Kind::Download => "download",
        Kind::Halted | Kind::CaptureFailed | Kind::UploadFailed => "error",
        Kind::Extracted => "extracted",
        Kind::Update => "update",
        Kind::Request => "request",
        Kind::Playing => "playing",
        Kind::Chat => "message",
        Kind::Missed => "missed",
        Kind::Support => "support",
        Kind::Captured | Kind::SavedLocally => "screenshot",
        Kind::Uploading | Kind::MissingPhoto => "uploading",
        Kind::Uploaded => "uploaded",
        Kind::Climb | Kind::Top100 => "rankup",
        Kind::Lead | Kind::LeadFriends | Kind::Top3 => "lead",
    }
}

fn exit(notice: &Notice) -> &'static str {
    if notice.kind != Kind::Achievement {
        return "out-regular";
    }
    match notice.tier {
        Tier::Platinum => "out-platinum",
        Tier::Ultra => "out-ultra",
        Tier::Rare => "out-rare",
        Tier::Common if notice.hidden => "out-rare",
        Tier::Common => "out-regular",
    }
}

fn start(set: Bank, cue: &'static str, theme: Option<PathBuf>) {
    let preferences = crate::services::prefs::get();
    if std::env::var_os("HYDRA_MUTE").is_some() {
        log::info!(target: "hydra::notices", "sound {cue} (muted)");
        return;
    }
    let volume = preferences
        .get("achievementSoundVolume")
        .and_then(Value::as_f64)
        .unwrap_or(0.15) as f32;
    let classic = format!("c-{cue}");
    let Some(bytes) = set
        .iter()
        .find(|(name, _)| *name == cue || *name == classic)
        .map(|(_, bytes)| *bytes)
    else {
        return;
    };
    let turn = {
        let mut playing = lock(&PLAYING);
        playing.turn += 1;
        playing.held = None;
        playing.turn
    };
    let spawned = std::thread::Builder::new()
        .name("notice-sound".into())
        .spawn(move || {
            let themed = theme.and_then(|path| load(Source::Theme(path)));
            let Some(sound) = themed.or_else(|| load(Source::Cue(bytes))) else {
                return;
            };
            let mut playing = lock(&PLAYING);
            if playing.turn == turn {
                playing.held = Some(sound::play_held(&sound, volume, FADE));
            }
        });
    if let Err(error) = spawned {
        log::warn!(target: "hydra::notices", "sound thread: {error}");
    }
}

fn load(source: Source) -> Option<Sound> {
    let cached = lock(&CACHE)
        .sounds
        .iter()
        .find(|(known, _)| *known == source)
        .map(|(_, sound)| sound.clone());
    let sound = match cached {
        Some(sound) => sound,
        None => {
            let loaded = match &source {
                Source::Cue(bytes) => sound::load_bytes(bytes, GAIN),
                Source::Theme(path) => sound::load(path),
            };
            match loaded {
                Ok(sound) => sound,
                Err(error) => {
                    log::warn!(target: "hydra::notices", "sound: {error}");
                    return None;
                }
            }
        }
    };
    keep(source, sound.clone());
    Some(sound)
}

fn keep(source: Source, sound: Sound) {
    let used = {
        let mut cache = lock(&CACHE);
        cache.used += 1;
        if !cache.sounds.iter().any(|(known, _)| *known == source) {
            cache.sounds.push((source, sound));
        }
        cache.used
    };
    std::thread::spawn(move || {
        std::thread::sleep(IDLE_RELEASE);
        let mut cache = lock(&CACHE);
        if cache.used == used {
            cache.sounds = Vec::new();
        }
    });
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

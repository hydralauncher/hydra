//! The PS4 PKG job, one at a time.
//!
//! A job extracts a game PKG or applies an update; it is not a download,
//! but the downloads list, the sidebar's download icon and the game page
//! follow it through its events (`subscribe`): `Start`, `Progress` (at most
//! every 200ms between 0 and 1), then `Done`, `Error` or `Cancelled`. A job
//! for a game keeps it from launching (`is_running_for`).
//!
//! Any caller queues one with `run` (blocking: call it on a worker thread):
//! the classics Play of a PKG disc (`actions::extract_game_pkg`), an update
//! from the game settings or the context menu (`actions::apply_update`), a
//! port's ROM picker (the PS4 ports), each with its own `work`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hydra_db::{Db, keys};
use serde_json::{Map, Value};

use super::info::{Error, ErrorCode};
use super::install::Cancel;

const PROGRESS_EVENT_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Update,
    Extract,
    Dlc,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Update => "update",
            Mode::Extract => "extract",
            Mode::Dlc => "dlc",
        }
    }
}

/// A job event's phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Start,
    Progress,
    Done,
    Error,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    NotUpdate,
    NotDlc,
    DlcInstalled,
    Unsupported,
    NoGameFolder,
    OtherGame,
    NotNewer,
    NoSpace,
    KeysUnavailable,
    GameRunning,
    Cancelled,
    Busy,
    Failed,
}

impl Failure {
    pub fn as_str(self) -> &'static str {
        match self {
            Failure::NotUpdate => "not_update",
            Failure::NotDlc => "not_dlc",
            Failure::DlcInstalled => "dlc_installed",
            Failure::Unsupported => "unsupported",
            Failure::NoGameFolder => "no_game_folder",
            Failure::OtherGame => "other_game",
            Failure::NotNewer => "not_newer",
            Failure::NoSpace => "no_space",
            Failure::KeysUnavailable => "keys_unavailable",
            Failure::GameRunning => "game_running",
            Failure::Cancelled => "cancelled",
            Failure::Busy => "busy",
            Failure::Failed => "failed",
        }
    }

    /// The toast's `game_details` string.
    pub fn message_key(self) -> &'static str {
        match self {
            Failure::NotUpdate => "game_details.ps4_update_not_update",
            Failure::NotDlc => "game_details.ps4_dlc_not_dlc",
            Failure::DlcInstalled => "game_details.ps4_dlc_installed",
            Failure::Unsupported => "game_details.ps4_pkg_unsupported",
            Failure::NoGameFolder => "game_details.ps4_update_no_game_folder",
            Failure::OtherGame => "game_details.ps4_update_other_game",
            Failure::NotNewer => "game_details.ps4_update_not_newer",
            Failure::NoSpace => "game_details.ps4_update_no_space",
            Failure::KeysUnavailable => "game_details.ps4_pkg_keys_unavailable",
            Failure::GameRunning => "game_details.ps4_update_game_running",
            Failure::Busy => "game_details.ps4_pkg_busy",
            Failure::Cancelled | Failure::Failed => "game_details.ps4_pkg_failed",
        }
    }
}

/// What a job's error tells the user; bad keys and the rest are a plain
/// failure.
pub fn failure_of(error: &Error) -> Failure {
    match error.code {
        ErrorCode::MissingBaseGame => Failure::NoGameFolder,
        ErrorCode::OtherGame => Failure::OtherGame,
        ErrorCode::NotNewer => Failure::NotNewer,
        ErrorCode::NoSpace => Failure::NoSpace,
        ErrorCode::KeysUnavailable => Failure::KeysUnavailable,
        ErrorCode::Cancelled => Failure::Cancelled,
        _ => Failure::Failed,
    }
}

/// "0109" → "01.09".
pub fn format_version(version: Option<&str>) -> Option<String> {
    let digits: String = version?.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    Some(if digits.len() > 2 {
        format!(
            "{}.{}",
            &digits[..digits.len() - 2],
            &digits[digits.len() - 2..]
        )
    } else {
        digits
    })
}

/// The versions a job shows (an update's new and current ones).
#[derive(Clone, Debug, Default)]
pub struct Versions {
    pub version: Option<String>,
    pub current_version: Option<String>,
}

#[derive(Clone, Debug)]
pub struct JobEvent {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub mode: Mode,
    pub phase: Phase,
    pub progress: f64,
    pub version: Option<String>,
    pub current_version: Option<String>,
    pub reason: Option<Failure>,
}

impl JobEvent {
    /// The game the job writes, as `shop:objectId` (a download's id).
    pub fn game_id(&self) -> String {
        keys::game(&self.shop, &self.object_id)
    }
}

type Listener = Arc<dyn Fn(&JobEvent) + Send + Sync>;

struct Running {
    object_id: String,
    cancel: Cancel,
    /// The last start / progress event (what a late view shows).
    last: Option<JobEvent>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());

fn running() -> std::sync::MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every job's events, for every window. Listeners run on the job's thread.
pub fn subscribe(listener: impl Fn(&JobEvent) + Send + Sync + 'static) {
    LISTENERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Arc::new(listener));
}

fn send(event: &JobEvent) {
    if matches!(event.phase, Phase::Start | Phase::Progress)
        && let Some(running) = running().as_mut()
    {
        running.last = Some(event.clone());
    }
    let listeners: Vec<Listener> = LISTENERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for listener in listeners {
        listener(event);
    }
}

/// The running job's last start / progress event.
pub fn current() -> Option<JobEvent> {
    running().as_ref().and_then(|r| r.last.clone())
}

pub fn is_running() -> bool {
    running().is_some()
}

/// The game's files are being written, so it must not start. A finished
/// download extracting its PKGs into the game counts too.
pub fn is_running_for(object_id: &str) -> bool {
    let job = running().as_ref().is_some_and(|r| r.object_id == object_id);
    job || super::download::is_extracting_for(object_id)
}

pub fn cancel() {
    if let Some(running) = running().as_ref() {
        running.cancel.cancel();
    }
}

/// `work` gets the cancel token and a progress callback (0..1) and answers
/// the version to show; Err(Busy) while another job runs. Blocks until the
/// job ends.
pub fn run(
    db: &Db,
    shop: &str,
    object_id: &str,
    mode: Mode,
    versions: Versions,
    work: impl FnOnce(&Cancel, &(dyn Fn(f64) + Sync)) -> Result<Option<String>, Error>,
) -> Result<Option<String>, Failure> {
    let cancel = Cancel::new();
    {
        let mut slot = running();
        if slot.is_some() {
            return Err(Failure::Busy);
        }
        *slot = Some(Running {
            object_id: object_id.to_string(),
            cancel: cancel.clone(),
            last: None,
        });
    }
    let title = db
        .get_in::<Map<String, Value>>(keys::GAMES, &keys::game(shop, object_id))
        .and_then(|g| g.get("title").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let event = |phase: Phase, progress: f64| JobEvent {
        shop: shop.to_string(),
        object_id: object_id.to_string(),
        title: title.clone(),
        mode,
        phase,
        progress,
        version: versions.version.clone(),
        current_version: versions.current_version.clone(),
        reason: None,
    };
    let last_sent: Mutex<Option<Instant>> = Mutex::new(None);
    let on_progress = |progress: f64| {
        let now = Instant::now();
        {
            let mut last = last_sent.lock().unwrap_or_else(|e| e.into_inner());
            if progress > 0.0
                && progress < 1.0
                && last.is_some_and(|at| now - at < PROGRESS_EVENT_INTERVAL)
            {
                return;
            }
            *last = Some(now);
        }
        send(&event(Phase::Progress, progress));
    };
    send(&event(Phase::Start, 0.0));
    let result = work(&cancel, &on_progress);
    // the job ends before its last event, so the event's listeners see the
    // game free to launch again
    *running() = None;
    match result {
        Ok(version) => {
            send(&JobEvent {
                version: version.clone(),
                ..event(Phase::Done, 1.0)
            });
            Ok(version)
        }
        Err(error) => {
            let reason = failure_of(&error);
            if reason != Failure::Cancelled {
                log::error!("PS4 PKG job failed: {error}");
            }
            send(&JobEvent {
                reason: Some(reason),
                ..event(
                    if reason == Failure::Cancelled {
                        Phase::Cancelled
                    } else {
                        Phase::Error
                    },
                    0.0,
                )
            });
            Err(reason)
        }
    }
}

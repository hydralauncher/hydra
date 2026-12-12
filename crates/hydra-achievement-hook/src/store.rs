use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
use windows::core::PCWSTR;

use crate::log::{data_folder, info};

const WAKE_EVENT: &str = r"Local\HydraNeoAchievementWake";

const EARNED_REFRESH: Duration = Duration::from_secs(1);
const SAVE_RETRY: Duration = Duration::from_secs(2);

static SENDER: OnceLock<Sender<(String, bool)>> = OnceLock::new();
static PATH: OnceLock<PathBuf> = OnceLock::new();
static GENERATION: AtomicUsize = AtomicUsize::new(0);
static EARNED: Mutex<Earned> = Mutex::new(Earned {
    names: None,
    modified: None,
    checked: None,
});

struct Earned {
    names: Option<HashSet<String>>,
    modified: Option<SystemTime>,
    checked: Option<Instant>,
}

pub(crate) fn start(app_id: &str) {
    let Some(path) = data_folder().map(|folder| folder.join(app_id).join("achievements.json"))
    else {
        info!("No local data folder: unlocks will not be saved");
        return;
    };
    let (sender, receiver) = channel();
    if SENDER.set(sender).is_err() {
        return;
    }
    let _ = PATH.set(path.clone());
    let _ = std::thread::Builder::new()
        .name("hydra-achievements-store".into())
        .spawn(move || write_loop(path, receiver));
}

pub(crate) fn record(name: String) {
    send(name, true);
}

pub(crate) fn restore(name: String) {
    send(name, false);
}

pub(crate) fn earned(name: &str) -> bool {
    let Some(path) = PATH.get() else {
        return false;
    };
    let mut earned = EARNED.lock().unwrap_or_else(|error| error.into_inner());
    refresh(path, &mut earned);
    earned
        .names
        .as_ref()
        .is_some_and(|names| names.contains(name))
}

pub(crate) fn generation() -> usize {
    if let Some(path) = PATH.get() {
        refresh(
            path,
            &mut EARNED.lock().unwrap_or_else(|error| error.into_inner()),
        );
    }
    GENERATION.load(Ordering::Acquire)
}

fn refresh(path: &Path, earned: &mut Earned) {
    let stale = earned
        .checked
        .is_none_or(|checked| checked.elapsed() >= EARNED_REFRESH);
    if !stale {
        return;
    }
    earned.checked = Some(Instant::now());
    let modified = modified(path);
    if (earned.names.is_none() || modified != earned.modified)
        && let Some(unlocks) = load(path)
    {
        earned.modified = modified;
        replace_names(earned, unlocks.keys().cloned().collect());
    }
}

fn replace_names(earned: &mut Earned, names: HashSet<String>) {
    if earned
        .names
        .as_ref()
        .is_some_and(|known| !known.is_subset(&names))
    {
        GENERATION.fetch_add(1, Ordering::AcqRel);
    }
    earned.names = Some(names);
}

fn remember(path: &Path, unlocks: &Map<String, Value>) {
    let mut earned = EARNED.lock().unwrap_or_else(|error| error.into_inner());
    replace_names(&mut earned, unlocks.keys().cloned().collect());
    earned.modified = modified(path);
    earned.checked = Some(Instant::now());
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

fn send(name: String, fresh: bool) {
    if let Some(sender) = SENDER.get() {
        let _ = sender.send((name, fresh));
    }
}

fn load(path: &Path) -> Option<Map<String, Value>> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
            .ok()?
            .as_object()
            .cloned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Map::new()),
        Err(_) => None,
    }
}

fn save(path: &Path, unlocks: &Map<String, Value>) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let text = serde_json::to_vec_pretty(unlocks).map_err(std::io::Error::other)?;
    let partial = path.with_extension("json.partial");
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, path)
}

fn write_loop(path: PathBuf, receiver: Receiver<(String, bool)>) {
    info!(
        "Recording unlocks to {} ({} already there)",
        path.display(),
        load(&path).map_or(0, |unlocks| unlocks.len())
    );
    let mut pending: Vec<(String, bool)> = Vec::new();
    let mut unreadable = false;
    let mut unsaved = false;
    loop {
        if pending.is_empty() {
            let Ok(first) = receiver.recv() else {
                return;
            };
            pending.push(first);
        } else {
            match receiver.recv_timeout(SAVE_RETRY) {
                Ok(next) => pending.push(next),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        pending.extend(receiver.try_iter());
        let Some(mut unlocks) = load(&path) else {
            if !unreadable {
                unreadable = true;
                info!(
                    "Could not read {}: keeping this session's unlocks in memory and retrying every {} s",
                    path.display(),
                    SAVE_RETRY.as_secs()
                );
            }
            continue;
        };
        if std::mem::take(&mut unreadable) {
            info!("Read {} again", path.display());
        }
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as f64 / 1000.0)
            .unwrap_or(0.0);
        let batch = std::mem::take(&mut pending);
        let added: Vec<String> = batch
            .iter()
            .filter(|(name, fresh)| {
                if !fresh && unlocks.contains_key(name) {
                    return false;
                }
                unlocks.insert(
                    name.clone(),
                    json!({ "earned": true, "earned_time": seconds }),
                );
                true
            })
            .map(|(name, _)| name.clone())
            .collect();
        if added.is_empty() {
            continue;
        }
        match save(&path, &unlocks) {
            Ok(()) => {
                unsaved = false;
                remember(&path, &unlocks);
                wake_hydra();
                info!("Unlocked {}", added.join(", "));
            }
            Err(error) => {
                if !unsaved {
                    unsaved = true;
                    info!(
                        "Could not save {}: {error}; keeping them in memory and retrying every {} s",
                        added.join(", "),
                        SAVE_RETRY.as_secs()
                    );
                }
                pending = batch;
            }
        }
    }
}

fn wake_hydra() {
    let name: Vec<u16> = WAKE_EVENT.encode_utf16().chain(Some(0)).collect();
    if let Ok(event) = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) } {
        unsafe {
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
        }
    }
}

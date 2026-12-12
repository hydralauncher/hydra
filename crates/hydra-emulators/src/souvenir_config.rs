//! The emulator achievement tracking switches, the souvenir sessions and
//! the settings Hydra puts back when tracking stops: the RetroArch, PPSSPP
//! and Dolphin souvenir sessions and their launch arguments, DuckStation's
//! file logging and its restore, RetroArch's achievement screenshots
//! restored from the backups older builds stored, the config value helpers
//! and what a tracking preference change does. RPCS3's session (its config
//! with exclusive fullscreen off) is `crate::rpcs3_session_config`.
//!
//! There are no Linux Wayland game capture sessions yet (the ScreenCast
//! portal and its PipeWire stream), so there is none to prepare or stop.
//!
//! The DuckStation switch and the restores write emulator configs:
//! `HYDRA_RA_EMULATOR_SYNC_DRY_RUN=1` logs them instead (test data copies
//! carry the real configs' paths).

use std::fs;
use std::path::{Path, PathBuf};

use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{paths, ra_credentials};

pub const RETROARCH_BACKUPS: &str = "retroarch-souvenir-config-backups";
pub const DUCKSTATION_BACKUPS: &str = "duckstation-souvenir-config-backups";

const AUTO_SCREENSHOT_KEY: &str = "cheevos_auto_screenshot";
const SCREENSHOT_DIRECTORY_KEY: &str = "screenshot_directory";

/// The preferences that switch emulator achievement tracking.
const TRACKING_KEYS: [&str; 3] = [
    "enableAchievementSouvenirs",
    "retroAchievementsWebApiKey",
    "retroAchievementsUsername",
];

/// A backup without `originalScreenshotDirectoryLine` (older backups) leaves
/// that line alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetroArchBackup {
    pub config_path: String,
    pub original_line: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "double_option"
    )]
    pub original_screenshot_directory_line: Option<Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuckStationBackup {
    pub config_path: String,
    pub original_line: Option<String>,
}

/// `undefined` (absent) vs `null` vs a string.
mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        value: &Option<Option<String>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        value.as_ref().map(Option::as_deref).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Option<String>>, D::Error> {
        Option::<String>::deserialize(d).map(Some)
    }
}

fn split_lines(content: &str) -> Vec<String> {
    content
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect()
}

fn cfg_key_line(line: &str, key: &str) -> bool {
    line.find('=').is_some_and(|i| line[..i].trim() == key)
}

/// The original line back, or the key's line removed when there was none.
pub fn restore_cfg_line(content: &str, key: &str, original: Option<&str>) -> String {
    let mut lines = split_lines(content);
    let index = lines.iter().position(|l| cfg_key_line(l, key));
    match (original, index) {
        (None, Some(i)) => {
            lines.remove(i);
        }
        (None, None) => {}
        (Some(line), None) => lines.push(line.to_string()),
        (Some(line), Some(i)) => lines[i] = line.to_string(),
    }
    lines.join("\n")
}

pub fn restore_retroarch_values(
    content: &str,
    original_auto_screenshot: Option<&str>,
    original_screenshot_directory: Option<Option<&str>>,
) -> String {
    let restored = restore_cfg_line(content, AUTO_SCREENSHOT_KEY, original_auto_screenshot);
    match original_screenshot_directory {
        None => restored,
        Some(line) => restore_cfg_line(&restored, SCREENSHOT_DIRECTORY_KEY, line),
    }
}

/// The key's line in `[section]` back to the original (or removed); a missing
/// original goes first in the section.
pub fn restore_ini_value(
    content: &str,
    section: &str,
    key: &str,
    original: Option<&str>,
) -> String {
    let mut lines = split_lines(content);
    let wanted = format!("[{}]", section.to_lowercase());
    let Some(start) = lines.iter().position(|l| l.trim().to_lowercase() == wanted) else {
        return content.to_string();
    };
    let key_line = |line: &str| {
        line.find('=')
            .is_some_and(|i| line[..i].trim().to_lowercase() == key.to_lowercase())
    };
    for i in start + 1..lines.len() {
        if lines[i].trim().starts_with('[') {
            break;
        }
        if !key_line(&lines[i]) {
            continue;
        }
        match original {
            None => {
                lines.remove(i);
            }
            Some(line) => lines[i] = line.to_string(),
        }
        return lines.join("\n");
    }
    if let Some(line) = original {
        lines.insert(start + 1, line.to_string());
    }
    lines.join("\n")
}

fn write_config(path: &str, content: &str, what: &str) -> std::io::Result<()> {
    if crate::ra_credentials::dry_run() {
        log::info!("[dry-run] {what}: would write {path}");
        return Ok(());
    }
    fs::write(path, content)
}

/// Each backup's file put back; the ones that failed are kept for next time.
fn restore_backups<B: Serialize + for<'de> Deserialize<'de>>(
    db: &Db,
    key: &str,
    what: &str,
    restore: impl Fn(&B, &str) -> String,
    path_of: impl Fn(&B) -> &str,
) {
    let backups: Vec<B> = match db.get_value(key) {
        None => Vec::new(),
        Some(value) => match serde_json::from_value(value) {
            Ok(backups) => backups,
            Err(e) => {
                log::error!("Failed to read {what} backups: {e}");
                return;
            }
        },
    };
    let mut retained = Vec::new();
    for backup in backups {
        let path = path_of(&backup).to_string();
        if !Path::new(&path).exists() {
            continue;
        }
        let result = fs::read_to_string(&path).and_then(|content| {
            let restored = restore(&backup, &content);
            if restored != content {
                write_config(&path, &restored, what)?;
            }
            Ok(())
        });
        match result {
            Ok(()) => log::info!("Restored {what}: {path}"),
            Err(e) => {
                log::error!("Failed to restore {what}: {e}");
                retained.push(backup);
            }
        }
    }
    if crate::ra_credentials::dry_run() {
        return;
    }
    if retained.is_empty() {
        let _ = db.delete(key);
    } else {
        let _ = db.put(key, &retained);
    }
}

pub fn restore_retroarch_achievement_screenshots(db: &Db) {
    restore_backups::<RetroArchBackup>(
        db,
        RETROARCH_BACKUPS,
        "RetroArch achievement screenshots",
        |b, content| {
            restore_retroarch_values(
                content,
                b.original_line.as_deref(),
                b.original_screenshot_directory_line
                    .as_ref()
                    .map(Option::as_deref),
            )
        },
        |b| &b.config_path,
    );
}

pub fn restore_duckstation_file_logging(db: &Db) {
    restore_backups::<DuckStationBackup>(
        db,
        DUCKSTATION_BACKUPS,
        "DuckStation file logging",
        |b, content| restore_ini_value(content, "Logging", "LogToFile", b.original_line.as_deref()),
        |b| &b.config_path,
    );
}

/// On unless turned off, off by default on Linux.
pub fn souvenirs_enabled(preference: Option<bool>, platform: &str) -> bool {
    preference.unwrap_or(platform != "linux")
}

/// The OS as `win32`, `darwin` or its Rust name (`linux`).
pub fn platform() -> &'static str {
    match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tracking {
    pub souvenirs: bool,
    pub realtime_unlocks: bool,
}

impl Tracking {
    pub fn active(self) -> bool {
        self.souvenirs || self.realtime_unlocks
    }
}

/// Souvenirs, or achievement notifications (on unless turned off), need the
/// game's window on screen.
pub fn needs_overlay_visibility(prefs: &Map<String, Value>, tracking: Tracking) -> bool {
    tracking.souvenirs
        || prefs
            .get("achievementNotificationsEnabled")
            .and_then(Value::as_bool)
            != Some(false)
}

pub fn resolve_tracking(
    prefs: &Map<String, Value>,
    has_subscription: bool,
    platform: &str,
) -> Tracking {
    let text = |k: &str| {
        prefs
            .get(k)
            .and_then(Value::as_str)
            .is_some_and(|v| !v.is_empty())
    };
    Tracking {
        souvenirs: has_subscription
            && souvenirs_enabled(
                prefs
                    .get("enableAchievementSouvenirs")
                    .and_then(Value::as_bool),
                platform,
            ),
        realtime_unlocks: text("retroAchievementsWebApiKey") && text("retroAchievementsUsername"),
    }
}

/// What a tracking preference patch does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackingChange {
    /// No tracking preference changed.
    None,
    /// Souvenirs turned on: RetroArch's screenshots restored (Linux also
    /// prepares the running games' capture sessions).
    SouvenirsEnabled,
    /// Still tracking (Linux stops its souvenir capture sessions when the
    /// souvenir switch changed).
    StillActive { souvenirs_switched: bool },
    /// Tracking stopped: the souvenir sessions end and both emulators'
    /// settings are put back.
    Stopped { souvenirs_switched: bool },
}

/// The change a preference patch makes.
pub fn tracking_change(
    patch: &Map<String, Value>,
    updated: &Map<String, Value>,
    has_subscription: bool,
    platform: &str,
) -> TrackingChange {
    if !TRACKING_KEYS.iter().any(|k| patch.contains_key(*k)) {
        return TrackingChange::None;
    }
    if patch.get("enableAchievementSouvenirs") == Some(&Value::Bool(true)) {
        return TrackingChange::SouvenirsEnabled;
    }
    let souvenirs_switched = patch.contains_key("enableAchievementSouvenirs");
    if resolve_tracking(updated, has_subscription, platform).active() {
        TrackingChange::StillActive { souvenirs_switched }
    } else {
        TrackingChange::Stopped { souvenirs_switched }
    }
}

/// The change's emulator side. Blocking (config files): run it on a worker.
pub fn apply_tracking_change(db: &Db, change: TrackingChange) {
    match change {
        TrackingChange::SouvenirsEnabled => {
            restore_retroarch_achievement_screenshots(db);
            // no Wayland capture sessions to prepare yet (Linux)
        }
        TrackingChange::Stopped { .. } => {
            crate::session::stop_all_souvenir_capture_sessions();
            restore_retroarch_achievement_screenshots(db);
            restore_duckstation_file_logging(db);
        }
        // no Wayland capture sessions to stop yet when the souvenir switch
        // changes (Linux)
        TrackingChange::StillActive { .. } | TrackingChange::None => {}
    }
}

/// The stored preferences and the stored user's subscription.
pub fn load_tracking(db: &Db) -> Tracking {
    let prefs = match db.get::<Value>(keys::USER_PREFERENCES) {
        Some(Value::Object(prefs)) => prefs,
        _ => Map::new(),
    };
    resolve_tracking(
        &prefs,
        hydra_core::subscription::has_active_subscription(db),
        platform(),
    )
}

// ---- the souvenir sessions ---------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionKind {
    RetroArch,
    Ppsspp,
    Dolphin,
    /// RPCS3's session config (`crate::rpcs3_session_config`).
    Rpcs3,
}

/// What a launch adds to the emulator's arguments, the log the watcher reads
/// and what to remove afterwards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SouvenirSession {
    pub kind: SessionKind,
    pub launch_arguments: Vec<String>,
    pub log_path: Option<PathBuf>,
    pub log_offset: Option<u64>,
    pub session_directory: Option<PathBuf>,
    pub cleanup_file_paths: Vec<PathBuf>,
}

pub fn retroarch_log_launch_arguments(log_path: &Path) -> Vec<String> {
    vec![
        "--log-file".into(),
        log_path.to_string_lossy().into_owned(),
        "--verbose".into(),
    ]
}

/// PPSSPP's info log level (`AchievementsLevel`, `--loglevel`).
const PPSSPP_INFO_LOG_LEVEL: &str = "4";

/// `[Log] AchievementsEnabled = true` at the info level.
pub fn enable_ppsspp_achievement_log(content: &str) -> String {
    let enabled = ra_credentials::set_ini_value(content, "Log", "AchievementsEnabled", "true");
    ra_credentials::set_ini_value(&enabled, "Log", "AchievementsLevel", PPSSPP_INFO_LOG_LEVEL)
}

pub fn ppsspp_launch_arguments(config_name: &str, log_path: &Path) -> Vec<String> {
    vec![
        format!("--config={config_name}"),
        format!("--loglevel={PPSSPP_INFO_LOG_LEVEL}"),
        format!("--log={}", log_path.to_string_lossy()),
    ]
}

/// The Dolphin options that log RetroAchievements to `Logs/dolphin.log`.
pub const DOLPHIN_LAUNCH_ARGUMENTS: [&str; 3] = [
    "--config=Logger.Options.WriteToFile=True",
    "--config=Logger.Options.Verbosity=4",
    "--config=Logger.Logs.RetroAchievements=True",
];

/// A new folder `<root>/<prefix>XXXXXX`.
fn make_temp_dir(root: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let mut last = None;
    for _ in 0..16 {
        let suffix: String = uuid::Uuid::new_v4().simple().to_string()[..6].to_string();
        let dir = root.join(format!("{prefix}{suffix}"));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("mkdtemp failed")))
}

/// The folder a session's log goes in: the Flatpak's own cache (the
/// sandbox can write there), else the temp folder.
fn session_root(executable_path: &str, flatpak_id: &str) -> PathBuf {
    if executable_path.contains(flatpak_id) {
        paths::home()
            .join(".var")
            .join("app")
            .join(flatpak_id)
            .join("cache")
    } else {
        std::env::temp_dir()
    }
}

/// RetroArch logs to a file of its own.
pub fn create_retroarch_session(db: &Db, executable_path: &str) -> Option<SouvenirSession> {
    restore_retroarch_achievement_screenshots(db);
    let root = session_root(executable_path, "org.libretro.RetroArch");
    match make_temp_dir(&root, "hydra-retroarch-achievements-") {
        Ok(dir) => {
            let log_path = dir.join("retroarch.log");
            log::info!(
                "Prepared RetroArch achievement session: {}",
                log_path.display()
            );
            Some(SouvenirSession {
                kind: SessionKind::RetroArch,
                launch_arguments: retroarch_log_launch_arguments(&log_path),
                log_path: Some(log_path),
                log_offset: Some(0),
                session_directory: Some(dir),
                cleanup_file_paths: Vec::new(),
            })
        }
        Err(e) => {
            log::error!("Failed to prepare RetroArch achievement session: {e}");
            None
        }
    }
}

/// A copy of ppsspp.ini with the achievement log on, beside it, and a log
/// file of its own.
pub fn create_ppsspp_session(executable_path: &str) -> Option<SouvenirSession> {
    let Some(config) =
        paths::find_existing(&ra_credentials::ppsspp_config_candidates(executable_path))
    else {
        log::warn!("Could not prepare PPSSPP souvenirs without ppsspp.ini ({executable_path})");
        return None;
    };
    let root = session_root(executable_path, "org.ppsspp.PPSSPP");
    let mut session_config: Option<PathBuf> = None;
    let mut session_dir: Option<PathBuf> = None;
    let result = (|| -> std::io::Result<SouvenirSession> {
        let dir = make_temp_dir(&root, "hydra-ppsspp-souvenirs-")?;
        session_dir = Some(dir.clone());
        let log_path = dir.join("ppsspp.log");
        let name = format!("hydra-souvenirs-{}.ini", uuid::Uuid::new_v4());
        let path = config.parent().unwrap_or(Path::new("")).join(&name);
        let content = fs::read_to_string(&config)?;
        session_config = Some(path.clone());
        fs::write(&path, enable_ppsspp_achievement_log(&content))?;
        Ok(SouvenirSession {
            kind: SessionKind::Ppsspp,
            launch_arguments: ppsspp_launch_arguments(&name, &log_path),
            log_path: Some(log_path),
            log_offset: Some(0),
            session_directory: Some(dir),
            cleanup_file_paths: vec![path],
        })
    })();
    match result {
        Ok(session) => Some(session),
        Err(e) => {
            if let Some(path) = session_config {
                let _ = fs::remove_file(path);
            }
            if let Some(dir) = session_dir {
                let _ = fs::remove_dir_all(dir);
            }
            log::error!("Failed to prepare PPSSPP souvenir session: {e}");
            None
        }
    }
}

/// Dolphin's own log, read from its current end.
pub fn create_dolphin_session(executable_path: &str) -> Option<SouvenirSession> {
    let log_path = crate::achievement_log::dolphin_log_path(executable_path)?;
    let offset = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
    Some(SouvenirSession {
        kind: SessionKind::Dolphin,
        launch_arguments: DOLPHIN_LAUNCH_ARGUMENTS
            .iter()
            .map(|a| a.to_string())
            .collect(),
        log_path: Some(log_path),
        log_offset: Some(offset),
        session_directory: None,
        cleanup_file_paths: Vec::new(),
    })
}

pub fn cleanup_session(session: Option<&SouvenirSession>) {
    let Some(session) = session else { return };
    for path in &session.cleanup_file_paths {
        if let Err(e) = fs::remove_file(path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            log::error!(
                "Failed to clean up emulator souvenir file {}: {e}",
                path.display()
            );
        }
    }
    if let Some(dir) = &session.session_directory {
        match fs::remove_dir_all(dir) {
            Ok(()) => log::info!(
                "Cleaned up emulator souvenir session ({:?}): {}",
                session.kind,
                dir.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log::error!("Failed to clean up emulator souvenir session: {e}"),
        }
    }
}

/// `[Logging] LogToFile = true`, the original line kept in
/// `duckstation-souvenir-config-backups` once per config.
pub fn enable_duckstation_file_logging(db: &Db) {
    let Some(config) = paths::find_existing(&paths::duckstation_config_candidates()) else {
        return;
    };
    let path = config.to_string_lossy().into_owned();
    let result = (|| -> Result<(), String> {
        let content = fs::read_to_string(&config).map_err(|e| e.to_string())?;
        let updated = ra_credentials::set_ini_value(&content, "Logging", "LogToFile", "true");
        if ra_credentials::dry_run() {
            log::info!("[dry-run] DuckStation file logging: would write {path}");
            return Ok(());
        }
        let mut backups: Vec<DuckStationBackup> = match db.get_value(DUCKSTATION_BACKUPS) {
            None => Vec::new(),
            Some(value) => serde_json::from_value(value).map_err(|e| e.to_string())?,
        };
        if !backups.iter().any(|b| b.config_path == path) {
            backups.push(DuckStationBackup {
                config_path: path.clone(),
                original_line: ra_credentials::get_ini_line(&content, "Logging", "LogToFile"),
            });
            db.put(DUCKSTATION_BACKUPS, &backups)
                .map_err(|e| e.to_string())?;
        }
        if updated != content {
            fs::write(&config, updated).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        log::error!("Failed to enable DuckStation file logging: {e}");
    }
}

/// What RPCS3's session needs (the API for the trophy catalogue).
#[derive(Clone, Copy, Default)]
pub struct PrepareOptions<'a> {
    pub api: Option<&'a hydra_core::api::HydraApi>,
    pub game: Option<&'a Map<String, Value>>,
    pub boot_target: Option<&'a str>,
}

/// RPCS3's session config; else the emulator signed into RetroAchievements,
/// then, while tracking is on, the session the launch needs (DuckStation only
/// turns its file log on; PCSX2 always logs; shadPS4 has no achievement log).
/// Blocking: run it on a worker.
pub fn prepare_emulator_souvenirs(
    db: &Db,
    system: &str,
    executable_path: Option<&str>,
    options: PrepareOptions,
) -> Option<SouvenirSession> {
    if system == "ps3" {
        return crate::rpcs3_session_config::create_session(
            db,
            options.api,
            options.game,
            options.boot_target,
        );
    }
    ra_credentials::sync(db, ra_credentials::Only::for_system(system));
    if !load_tracking(db).active() {
        return None;
    }
    match (system, executable_path) {
        ("ps1", _) => {
            enable_duckstation_file_logging(db);
            None
        }
        ("ps2" | "ps4", _) => None,
        ("psp", Some(exe)) => create_ppsspp_session(exe),
        ("dolphin", Some(exe)) => create_dolphin_session(exe),
        (_, Some(exe)) => create_retroarch_session(db, exe),
        _ => None,
    }
}

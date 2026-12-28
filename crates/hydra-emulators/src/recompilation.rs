//! Recompiled game ports: installing a port's release from GitHub, its
//! ROM, where it lives, its disc in the base game and its play sessions.
//!
//! The PS4 ports take the game as a folder (a dump with `eboot.bin` and
//! `sce_sys/param.sfo`, of one of the port's TITLE_IDs) and get its path in
//! their settings file; the INI writes and the online name are in
//! `recompilation_port_settings`, the trophies in `recompilation_trophies`,
//! `recompilation_trophy_watcher` and `recompilation_trophy_reset`.
//!
//! The cloud save steps of a session (the pre-launch sync, the post-exit
//! backup) are in `cloud_save_recompilation`. macOS app bundles aren't
//! handled yet.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use hydra_core::api::{HydraApi, Options};
use hydra_core::library_actions;
use hydra_db::{Db, SublevelCache, keys};
use hydra_launch::{overlay, watcher};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::recompilation_proton::{self as proton, PortPlatform};

const INSTALL_MARKER_FILE: &str = ".hydra-recompilation.json";
const ROM_CHOICE_FILE: &str = ".hydra-recompilation-rom.json";
const EXTRACTED_ROM_FOLDER: &str = ".hydra-rom";
const ARCHIVE_EXTENSIONS: [&str; 3] = [".zip", ".7z", ".rar"];
const ROM_SCAN_DEPTH: usize = 6;
const ROM_SEARCH_DEPTH: usize = 4;
const ROM_SEARCH_CACHE: Duration = Duration::from_secs(5 * 60);
const ROM_SEARCH_RETRY: Duration = Duration::from_secs(30);
const MAX_SEARCHED_ROM_FILES: usize = 5000;
const INES_HEADER_BYTES: usize = 16;
const LEGACY_INSTALL_FOLDER: &str = "recompilations";
const EXTERNAL_LAUNCH_POLL: Duration = Duration::from_secs(5);
const NEXT_PROCESSES_WAIT: Duration = Duration::from_millis(2500);
const DETAILS_CACHE: Duration = Duration::from_secs(10 * 60);
const EXECUTABLE_SCAN_DEPTH: usize = 3;
const MAX_NESTED_ARCHIVES: usize = 3;
const MAX_HASHED_ROM_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const READ_BUFFER_BYTES: usize = 1024 * 1024;
const PRESENCE_HEARTBEAT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ref {
    pub object_id: String,
    pub slug: String,
}

impl Ref {
    /// Digits for the object id, a safe slug.
    pub fn parse(object_id: &str, slug: &str) -> Option<Ref> {
        let id_ok = !object_id.is_empty()
            && object_id.len() <= 20
            && object_id.bytes().all(|b| b.is_ascii_digit());
        let slug_ok = !slug.is_empty()
            && slug.len() <= 100
            && slug.as_bytes()[0].is_ascii_alphanumeric()
            && slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        (id_ok && slug_ok).then(|| Ref {
            object_id: object_id.to_string(),
            slug: slug.to_string(),
        })
    }

    pub(crate) fn api_path(&self) -> String {
        format!(
            "/games/launchbox/{}/recompilations/{}",
            self.object_id, self.slug
        )
    }

    /// The port's library key.
    pub fn port_key(&self) -> String {
        keys::game("launchbox", &format!("{}:{}", self.object_id, self.slug))
    }

    pub fn base_key(&self) -> String {
        keys::game("launchbox", &self.object_id)
    }
}

// ---- events

/// What the recompilation code tells the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Install progress: "downloading", "extracting", "done" or "error".
    Install {
        slug: String,
        phase: &'static str,
        loaded: Option<u64>,
        total: Option<u64>,
        reason: Option<String>,
    },
    /// Preparation progress: "running", "done" or "error".
    Prepare {
        slug: String,
        phase: &'static str,
        step: Option<u32>,
        steps: Option<u32>,
        title: Option<String>,
        percent: Option<u32>,
    },
    /// A play session started or ended.
    Session,
    /// The library changed.
    Library,
    /// A warning toast (rom_version_warning) with the port name.
    RomVersionWarning(String),
    /// The pre-launch cloud save sync found a conflict: open
    /// `recompilation/<objectId>/<slug>?openCloudSaveConflict=1`.
    CloudSaveConflict { object_id: String, slug: String },
    /// An error toast (rom_update_required, a port that refuses other game
    /// versions): the port's name and the game version it needs.
    RomUpdateRequired { name: String, version: String },
}

static LISTENER: OnceLock<Box<dyn Fn(Event) + Send + Sync>> = OnceLock::new();

pub fn set_listener(listener: Box<dyn Fn(Event) + Send + Sync>) {
    let _ = LISTENER.set(listener);
}

pub(crate) fn emit(event: Event) {
    if let Some(listener) = LISTENER.get() {
        listener(event);
    }
}

fn install_progress(
    slug: &str,
    phase: &'static str,
    loaded: Option<u64>,
    total: Option<u64>,
    reason: Option<String>,
) {
    {
        let mut last = LAST_PROGRESS.lock().unwrap_or_else(PoisonError::into_inner);
        let last = last.get_or_insert_with(HashMap::new);
        if matches!(
            phase,
            "downloading" | "extracting" | "uninstalling" | "identifying"
        ) {
            last.insert(slug.to_string(), (phase, loaded, total));
        } else {
            last.remove(slug);
        }
    }
    emit(Event::Install {
        slug: slug.to_string(),
        phase,
        loaded,
        total,
        reason,
    });
}

// ---- metadata

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RomMeta {
    #[serde(default)]
    pub path: Option<RomPath>,
    #[serde(default)]
    pub once: bool,
    #[serde(default)]
    pub prepare_on_update: bool,
    #[serde(default)]
    pub copy_to: HashMap<String, String>,
    #[serde(default)]
    pub imported: Option<HashMap<String, Vec<String>>>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub sha1: Vec<String>,
    #[serde(default)]
    pub game_ids: Vec<String>,
    /// The game is a folder (a PS4 dump) holding these files, not a single
    /// ROM file.
    #[serde(default)]
    pub folder: Vec<String>,
    /// PS4 game IDs (TITLE_ID in sce_sys/param.sfo) the port runs; a folder
    /// of another game is refused.
    #[serde(default)]
    pub title_ids: Vec<String>,
    /// PS4 game versions (APP_VER in sce_sys/param.sfo) the port runs;
    /// others get a warning.
    #[serde(default)]
    pub app_versions: Vec<String>,
    /// The port refuses other versions: it can't start until the game is
    /// updated.
    #[serde(default)]
    pub require_app_version: bool,
    #[serde(default)]
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RomPath {
    #[serde(default)]
    pub arg: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub installer: Option<Vec<String>>,
    /// A .ini file takes a `key=value` line (its last key); others are JSON.
    #[serde(default)]
    pub config: Option<RomConfig>,
    /// Fixed `key=value` lines written to the port's INI files before each
    /// launch.
    #[serde(default)]
    pub settings: Vec<PortSetting>,
    /// Online play under the Hydra account's name.
    #[serde(default)]
    pub online: Option<OnlineMeta>,
}

/// One path, or one per system (`win32` / `linux`) for ports that keep the
/// file in different places.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum PortPath {
    Same(String),
    PerSystem(HashMap<String, String>),
}

impl PortPath {
    pub fn pick(&self) -> Option<&str> {
        self.pick_for(platform_key())
    }

    pub fn pick_for(&self, key: &str) -> Option<&str> {
        match self {
            PortPath::Same(path) => Some(path),
            PortPath::PerSystem(paths) => paths.get(key).map(String::as_str),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct RomConfig {
    pub file: PortPath,
    pub key: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortSetting {
    pub file: PortPath,
    /// Missing keys are appended in key order.
    pub values: BTreeMap<String, String>,
    /// The port's defaults, copied first when the file doesn't exist yet.
    #[serde(default)]
    pub seed_from: Option<String>,
}

/// Online play under the Hydra account's name: signed in, the port goes
/// online as that name unless the player set one in the port; signed out,
/// it starts offline.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineMeta {
    pub enabled_env: String,
    pub name_env: String,
    /// Where the port keeps a name the player chose (an INI file and its keys).
    pub name_config: NameConfig,
    /// Names the port refuses (it stops before the game starts).
    #[serde(default)]
    pub reserved_names: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NameConfig {
    pub file: PortPath,
    pub keys: Vec<String>,
}

pub(crate) fn meta_json() -> &'static Value {
    static META: OnceLock<Value> = OnceLock::new();
    META.get_or_init(|| {
        serde_json::from_str(include_str!("../data/recompilation-meta.json")).unwrap_or_default()
    })
}

/// The platform as the metadata keys it (`win32` / `linux`).
pub(crate) fn platform_key() -> &'static str {
    if cfg!(windows) { "win32" } else { "linux" }
}

/// The slugs in the metadata, in its order.
pub fn meta_slugs() -> Vec<String> {
    meta_json()
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

pub fn rom_meta(slug: &str) -> Option<RomMeta> {
    meta_json()
        .get(slug)?
        .get("rom")
        .filter(|r| !r.is_null())
        .and_then(|r| serde_json::from_value(r.clone()).ok())
}

pub fn hides_console(slug: &str) -> bool {
    meta_json()
        .get(slug)
        .and_then(|m| m.get("hideConsole"))
        .and_then(Value::as_bool)
        == Some(true)
}

pub fn executable_override(slug: &str) -> Option<String> {
    executable_override_for(slug, proton::port_platform(slug))
}

pub fn executable_override_for(slug: &str, platform: PortPlatform) -> Option<String> {
    meta_json()
        .get(slug)?
        .get("executable")?
        .get(platform.key())?
        .as_str()
        .map(str::to_string)
}

/// The port has an entry in recompilation-saves.json.
pub fn has_cloud_saves(slug: &str) -> bool {
    static SAVES: OnceLock<Value> = OnceLock::new();
    SAVES
        .get_or_init(|| {
            serde_json::from_str(include_str!("../data/recompilation-saves.json"))
                .unwrap_or_default()
        })
        .get(slug)
        .is_some()
}

// ---- paths

fn saved_install_directory(db: &Db, slug: &str) -> Option<PathBuf> {
    db.get_in::<String>(keys::RECOMPILATION_INSTALLS, slug)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub fn default_parents(downloads: &Path) -> [PathBuf; 2] {
    [
        downloads.to_path_buf(),
        downloads.join(LEGACY_INSTALL_FOLDER),
    ]
}

fn has_marker_of(dir: &Path, slug: &str) -> bool {
    read_marker(dir).is_some_and(|m| m.slug == slug)
}

fn last_install_parent(db: &Db) -> Option<PathBuf> {
    db.get::<String>(keys::RECOMPILATION_LAST_PARENT)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// The port's install folder, after reading its marker so
/// [`proton::port_platform`] knows whether it runs through Proton.
pub fn load_port_runtime(db: &Db, slug: &str, downloads: &Path) -> PathBuf {
    let install = install_directory(db, slug, downloads);
    if let Some(marker) = read_marker(&install).filter(|m| m.slug == slug) {
        proton::remember_port_runtime(slug, marker.executable_path.as_deref());
    }
    install
}

pub fn install_directory(db: &Db, slug: &str, downloads: &Path) -> PathBuf {
    if let Some(saved) = saved_install_directory(db, slug)
        && has_marker_of(&saved, slug)
    {
        return saved;
    }
    let [default_parent, legacy_parent] = default_parents(downloads);
    let legacy = legacy_parent.join(slug);
    if has_marker_of(&legacy, slug) {
        return legacy;
    }
    let default = default_parent.join(slug);
    if has_marker_of(&default, slug) {
        return default;
    }
    last_install_parent(db).map_or(default, |parent| parent.join(slug))
}

pub fn is_folder_missing(db: &Db, slug: &str) -> bool {
    saved_install_directory(db, slug).is_some_and(
        |saved| matches!(fs::metadata(&saved), Err(e) if e.kind() == std::io::ErrorKind::NotFound),
    )
}

#[derive(Clone, Debug, Default, serde::Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub slug: String,
    pub object_id: String,
    pub version: String,
    pub asset_name: String,
    pub executable_path: Option<String>,
    pub installed_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linked: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub installed_files: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub verified: bool,
}

impl Marker {
    pub fn is_linked(&self) -> bool {
        self.linked || self.asset_name.is_empty()
    }
}

pub fn read_marker(dir: &Path) -> Option<Marker> {
    let marker: Marker =
        serde_json::from_str(&fs::read_to_string(dir.join(INSTALL_MARKER_FILE)).ok()?).ok()?;
    if !marker.slug.is_empty() {
        proton::remember_port_runtime(&marker.slug, marker.executable_path.as_deref());
    }
    Some(marker)
}

fn write_marker(dir: &Path, marker: &Marker) -> std::io::Result<()> {
    fs::write(
        dir.join(INSTALL_MARKER_FILE),
        serde_json::to_string_pretty(marker).unwrap_or_default(),
    )
}

fn is_inside(child: &Path, parent: &Path) -> bool {
    child
        .strip_prefix(parent)
        .is_ok_and(|rel| !rel.as_os_str().is_empty())
}

/// The executable's folder when it's inside the install.
pub fn base_directory(install: &Path) -> PathBuf {
    let Some(exe) = read_marker(install).and_then(|m| m.executable_path) else {
        return install.to_path_buf();
    };
    let dir = Path::new(&exe)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    if dir == install || is_inside(&dir, install) {
        dir
    } else {
        install.to_path_buf()
    }
}

/// Expands <base>, <home>, <winLocalAppData>, <winAppData>, <xdgData>,
/// <xdgConfig>, <appData> and {romName}.
pub fn resolve_path(template: &str, base: &Path, rom_name: &str) -> PathBuf {
    resolve_path_in(template, base, rom_name, None)
}

pub fn resolve_path_in(
    template: &str,
    base: &Path,
    rom_name: &str,
    wine_prefix: Option<&Path>,
) -> PathBuf {
    let prefix = wine_prefix.map(proton::prefix_folders);
    let home = prefix
        .as_ref()
        .map(|p| p.home.clone())
        .unwrap_or_else(crate::paths::home);
    let xdg_dir = |variable: &str, fallback: PathBuf| {
        std::env::var_os(variable)
            .filter(|v| !v.is_empty() && crate::paths::test_home().is_none())
            .map(PathBuf::from)
            .unwrap_or(fallback)
    };
    let xdg = xdg_dir("XDG_DATA_HOME", home.join(".local").join("share"));
    let xdg_config = xdg_dir("XDG_CONFIG_HOME", home.join(".config"));
    let win_app_data = prefix
        .as_ref()
        .map(|p| p.app_data.clone())
        .unwrap_or_else(crate::paths::app_data);
    let win_local_app_data = prefix
        .as_ref()
        .map(|p| p.local_app_data.clone())
        .unwrap_or_else(crate::paths::local_app_data);
    let values: [(&str, String); 8] = [
        ("<base>", base.to_string_lossy().into_owned()),
        ("<home>", home.to_string_lossy().into_owned()),
        (
            "<winLocalAppData>",
            win_local_app_data.to_string_lossy().into_owned(),
        ),
        ("<winAppData>", win_app_data.to_string_lossy().into_owned()),
        ("<xdgData>", xdg.to_string_lossy().into_owned()),
        ("<xdgConfig>", xdg_config.to_string_lossy().into_owned()),
        (
            "<appData>",
            if cfg!(windows) || prefix.is_some() {
                win_app_data
            } else {
                xdg.clone()
            }
            .to_string_lossy()
            .into_owned(),
        ),
        ("{romName}", rom_name.to_string()),
    ];
    let mut out = String::new();
    let mut rest = template;
    'outer: while !rest.is_empty() {
        for (token, value) in &values {
            if let Some(after) = rest.strip_prefix(token) {
                out.push_str(value);
                rest = after;
                continue 'outer;
            }
        }
        let mut chars = rest.chars();
        out.push(chars.next().unwrap_or_default());
        rest = chars.as_str();
    }
    let normalized: PathBuf = Path::new(&out).components().collect();
    normalized
}

// ---- executables

fn looks_like_linux_executable(path: &Path) -> bool {
    if path.to_string_lossy().to_lowercase().ends_with(".appimage") {
        return true;
    }
    let mut header = [0u8; 4];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_ok()
        && header == [0x7f, b'E', b'L', b'F']
}

fn is_executable_candidate(path: &Path, platform: PortPlatform) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    let base = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if [
        "unins",
        "setup",
        "install",
        "crash",
        "vcredist",
        "vc_redist",
        "dxsetup",
    ]
    .iter()
    .any(|w| base.contains(w))
    {
        return false;
    }
    if platform == PortPlatform::Windows {
        return lower.ends_with(".exe");
    }
    let skipped = [".sh", ".txt", ".json", ".md"]
        .iter()
        .any(|e| lower.ends_with(e))
        || lower.contains(".so");
    !skipped && looks_like_linux_executable(path)
}

fn collect_executables(dir: &Path, depth: usize, platform: PortPlatform, out: &mut Vec<PathBuf>) {
    if depth > EXECUTABLE_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            collect_executables(&path, depth + 1, platform, out);
        } else if kind.is_file() && is_executable_candidate(&path, platform) {
            out.push(path);
        }
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let _ = fs::set_permissions(
            path,
            fs::Permissions::from_mode(meta.permissions().mode() | 0o111),
        );
    }
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

/// The override (or AppRun) inside the root.
pub fn declared_entry(root: &Path, override_name: Option<&str>) -> Option<PathBuf> {
    declared_entry_for(root, override_name, PortPlatform::native())
}

pub fn declared_entry_for(
    root: &Path,
    override_name: Option<&str>,
    platform: PortPlatform,
) -> Option<PathBuf> {
    let mut entries: Vec<&str> = override_name.into_iter().collect();
    if platform != PortPlatform::Windows {
        entries.push("AppRun");
    }
    for entry in entries {
        let path = root.join(entry);
        if !is_inside(&path, root) {
            continue;
        }
        if path.is_file() {
            make_executable(&path);
            return Some(path);
        }
    }
    None
}

/// The shallowest executable, preferring one named like the port.
pub fn find_executable(
    install: &Path,
    port_name: &str,
    override_name: Option<&str>,
) -> Option<PathBuf> {
    find_executable_for(install, port_name, override_name, PortPlatform::native())
}

pub fn find_executable_for(
    install: &Path,
    port_name: &str,
    override_name: Option<&str>,
    platform: PortPlatform,
) -> Option<PathBuf> {
    if let Some(declared) = declared_entry_for(install, override_name, platform) {
        return Some(declared);
    }
    let mut candidates = Vec::new();
    collect_executables(install, 0, platform, &mut candidates);
    let words: Vec<String> = port_name
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_string)
        .collect();
    let depth = |p: &Path| {
        p.strip_prefix(install)
            .map(|r| r.components().count())
            .unwrap_or(usize::MAX)
    };
    let matches = |p: &Path| {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        words.iter().any(|w| name.contains(w.as_str()))
    };
    candidates.sort_by(|a, b| {
        depth(a)
            .cmp(&depth(b))
            .then(matches(b).cmp(&matches(a)))
            .then(a.cmp(b))
    });
    candidates.into_iter().next()
}

#[cfg(unix)]
fn restore_executable_bits(dir: &Path, depth: usize) {
    if depth > EXECUTABLE_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() => restore_executable_bits(&path, depth + 1),
            Ok(t) if t.is_file() && looks_like_linux_executable(&path) => make_executable(&path),
            _ => {}
        }
    }
}

#[cfg(not(unix))]
fn restore_executable_bits(_dir: &Path, _depth: usize) {}

// ---- install state

static INSTALLING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static LAUNCHING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static PREPARING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static UNINSTALLING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static UNLINKING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static ACTIONS: Mutex<()> = Mutex::new(());

type SlugSet = Mutex<Option<HashSet<String>>>;

fn claim(set: &SlugSet, slug: &str, blockers: &[&SlugSet]) -> bool {
    let _guard = ACTIONS.lock().unwrap_or_else(PoisonError::into_inner);
    if blockers.iter().any(|blocker| set_has(blocker, slug)) {
        return false;
    }
    set_insert(set, slug);
    true
}
static IDENTIFYING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static VERSION_RECHECKS: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static LINKING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static LINKING_FOLDER: Mutex<Option<HashSet<String>>> = Mutex::new(None);

type Progress = (&'static str, Option<u64>, Option<u64>);

static LAST_PROGRESS: Mutex<Option<HashMap<String, Progress>>> = Mutex::new(None);

fn last_progress(slug: &str) -> Option<Progress> {
    LAST_PROGRESS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|m| m.get(slug).copied())
}

pub fn is_linking_folder(slug: &str) -> bool {
    set_has(&LINKING_FOLDER, slug)
}

pub fn is_busy(slug: &str) -> bool {
    set_has(&INSTALLING, slug)
        || set_has(&LAUNCHING, slug)
        || set_has(&PREPARING, slug)
        || set_has(&UNINSTALLING, slug)
        || set_has(&UNLINKING, slug)
}

fn set_has(set: &Mutex<Option<HashSet<String>>>, slug: &str) -> bool {
    set.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|s| s.contains(slug))
}

fn set_insert(set: &Mutex<Option<HashSet<String>>>, slug: &str) {
    set.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashSet::new)
        .insert(slug.to_string());
}

fn set_remove(set: &Mutex<Option<HashSet<String>>>, slug: &str) {
    if let Some(s) = set.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        s.remove(slug);
    }
}

fn prepare_progress(slug: &str, phase: &'static str, step: &PrepareStep) {
    if phase == "running" {
        set_insert(&PREPARING, slug);
    } else {
        set_remove(&PREPARING, slug);
    }
    emit(Event::Prepare {
        slug: slug.to_string(),
        phase,
        step: step.step,
        steps: step.steps,
        title: step.title.clone(),
        percent: step.percent,
    });
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct InstallState {
    pub installed: bool,
    pub is_installing: bool,
    pub is_preparing: bool,
    pub version: Option<String>,
    pub install_path: Option<String>,
    pub install_parent_path: String,
    pub executable_path: Option<String>,
    pub has_cloud_saves: bool,
    pub progress: Option<Progress>,
    pub linked: bool,
    pub verified: bool,
    pub is_identifying_version: bool,
    pub installed_file_count: usize,
    pub is_uninstalling: bool,
    pub runs_through_proton: bool,
}

pub fn install_state(db: &Db, r: &Ref, downloads: &Path) -> InstallState {
    let dir = install_directory(db, &r.slug, downloads);
    let marker = read_marker(&dir).filter(|m| m.slug == r.slug);
    let installed = marker.is_some();
    InstallState {
        installed,
        is_installing: set_has(&INSTALLING, &r.slug),
        is_preparing: set_has(&PREPARING, &r.slug),
        progress: last_progress(&r.slug),
        linked: marker.as_ref().is_some_and(Marker::is_linked),
        verified: marker
            .as_ref()
            .is_some_and(|m| m.verified || !m.version.is_empty()),
        is_identifying_version: set_has(&IDENTIFYING, &r.slug),
        installed_file_count: marker.as_ref().map_or(0, |m| m.installed_files.len()),
        is_uninstalling: set_has(&UNINSTALLING, &r.slug),
        runs_through_proton: marker
            .as_ref()
            .is_some_and(|m| proton::runs_through_proton(m.executable_path.as_deref())),
        version: marker.as_ref().map(|m| m.version.clone()),
        install_path: installed.then(|| dir.to_string_lossy().into_owned()),
        install_parent_path: dir
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        executable_path: marker.and_then(|m| m.executable_path),
        has_cloud_saves: has_cloud_saves(&r.slug),
    }
}

/// The file can't be opened for writing.
fn is_in_use(executable: Option<&str>) -> bool {
    let Some(executable) = executable else {
        return false;
    };
    match fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(executable)
    {
        Ok(_) => false,
        // EBUSY / ETXTBSY; on Windows a sharing violation (32)
        Err(e) => matches!(e.raw_os_error(), Some(16 | 26 | 32)),
    }
}

fn is_port_running(r: &Ref, executable: Option<&str>) -> bool {
    set_has(&LAUNCHING, &r.slug) || is_running(r) || is_in_use(executable)
}

pub fn pick_asset(assets: &[Value]) -> Option<&Value> {
    let pick = |os: &str| {
        assets.iter().find(|a| {
            a.get("isInstallTarget").and_then(Value::as_bool) == Some(true)
                && a.get("os").and_then(Value::as_str) == Some(os)
        })
    };
    let os = PortPlatform::native().os();
    pick(os).or_else(|| if os == "linux" { pick("windows") } else { None })
}

/// The asset's URL is github.com/<repo>/releases/download/<tag>/<file>
pub fn asset_from_repository(url: &str, repository: &str, tag: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return false;
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let Some(after) = rest.strip_prefix(&format!("{repository}/releases/download/")) else {
        return false;
    };
    let segments: Vec<&str> = after.split('/').collect();
    let decode = |s: &str| {
        let mut out = Vec::new();
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() + 0 && i + 2 <= b.len() - 1 {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        }
        String::from_utf8(out).ok()
    };
    segments.len() == 2 && !segments[1].is_empty() && decode(segments[0]).as_deref() == Some(tag)
}

struct Release {
    details: Value,
    version: String,
    asset_os: String,
    asset_name: String,
    asset_url: String,
    asset_size: u64,
    asset_sha256: Option<String>,
}

#[derive(Debug)]
struct InstallError(String);

fn fetch_release(api: &HydraApi, r: &Ref) -> Result<Release, InstallError> {
    let failed = |_| InstallError("install_failed".into());
    let details = api
        .get(&r.api_path(), &[], Options::public())
        .map_err(failed)?;
    let releases = api
        .get(
            &format!("{}/releases", r.api_path()),
            &[],
            Options::public(),
        )
        .map_err(failed)?;
    let list = releases
        .get("releases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let release = list
        .iter()
        .find(|r| r.get("isLatest").and_then(Value::as_bool) == Some(true))
        .or_else(|| list.first())
        .ok_or_else(|| InstallError("no_release_file".into()))?;
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let asset = pick_asset(&assets).ok_or_else(|| InstallError("no_release_file".into()))?;
    let url = asset.get("url").and_then(Value::as_str).unwrap_or_default();
    let repository = details
        .pointer("/repository/fullName")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let tag = release
        .get("tag")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !asset_from_repository(url, repository, tag) {
        return Err(InstallError("no_release_file".into()));
    }
    Ok(Release {
        version: release
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        asset_os: asset
            .get("os")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        asset_name: asset
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        asset_url: url.to_string(),
        asset_size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
        asset_sha256: asset
            .get("sha256")
            .and_then(Value::as_str)
            .map(str::to_string),
        details,
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `HYDRA_DEV_RECOMPILATION_ASSET=<archive>` (test runs only): an install
/// takes the release from the API as always, but its file is this local
/// archive instead of the download (a stand-in port, never the real one),
/// copied in over `HYDRA_DEV_RECOMPILATION_ASSET_MS` (default 6000 ms) with
/// the download's progress events.
fn dev_release_file() -> Option<PathBuf> {
    if !hydra_core::test_mode::account_writes_blocked() {
        return None;
    }
    std::env::var_os("HYDRA_DEV_RECOMPILATION_ASSET")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

/// The dev switch's "download": `local` into `dest` in 512 KiB steps
/// (the download's progress interval), paced over the switch's time.
fn copy_dev_release_file(
    local: &Path,
    dest: &Path,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    let data = fs::read(local).map_err(|e| e.to_string())?;
    let total = data.len() as u64;
    let duration = std::env::var("HYDRA_DEV_RECOMPILATION_ASSET_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(6000);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    const STEP: usize = 512 * 1024;
    let steps = data.len().div_ceil(STEP).max(1) as u64;
    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut loaded = 0u64;
    for chunk in data.chunks(STEP) {
        std::thread::sleep(std::time::Duration::from_millis(duration / steps));
        std::io::Write::write_all(&mut file, chunk).map_err(|e| e.to_string())?;
        loaded += chunk.len() as u64;
        on_progress(loaded, Some(total));
    }
    Ok(())
}

pub(crate) fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    let mut file = fs::File::open(path)?;
    let mut buf = vec![0u8; READ_BUFFER_BYTES];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

fn single_entry(dir: &Path) -> Option<fs::DirEntry> {
    let entries: Vec<_> = fs::read_dir(dir).ok()?.flatten().collect();
    (entries.len() == 1)
        .then(|| entries.into_iter().next())
        .flatten()
}

fn is_nested_archive(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".tar", ".tar.gz", ".tgz", ".appimage"]
        .iter()
        .any(|e| lower.ends_with(e))
}

/// Copies a folder over another: a symlink is copied as the link itself
/// (an AppImage's `squashfs-root` links its libraries and `AppRun`), not
/// what it points to.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)?.flatten() {
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        #[cfg(unix)]
        if kind.is_symlink() {
            let link = fs::read_link(entry.path())?;
            // an existing link is replaced; a real file or folder there
            // fails the copy
            if fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink()) {
                fs::remove_file(&target)?;
            }
            std::os::unix::fs::symlink(link, &target)?;
            continue;
        }
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            // the old file goes first, so a link left there by an
            // earlier install isn't written through
            #[cfg(unix)]
            if fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink()) {
                fs::remove_file(&target)?;
            }
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

const APPIMAGE_EXTRACT_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Some AppImages (Nix-built ones like bbport's) hold a compressed stream
/// before the image that 7-Zip opens instead, and symlinks 7-Zip refuses. The
/// AppImage's own extractor handles both; it lands in `squashfs-root`. Killed
/// after 10 minutes.
fn extract_appimage_with_itself(appimage: &Path, staging: &Path) -> Result<(), String> {
    let mut cmd = hydra_core::process::command(appimage);
    cmd.arg("--appimage-extract")
        .current_dir(staging)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // without Hydra's own AppImage variables
    for key in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        cmd.env_remove(key);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + APPIMAGE_EXTRACT_TIMEOUT;
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => {
                return Err(format!(
                    "--appimage-extract exited with {:?}",
                    status.code()
                ));
            }
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("--appimage-extract timed out".into());
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// 7-Zip, else (Linux, an AppImage 7-Zip can't open) the AppImage's own
/// extractor.
fn extract_release_archive(
    archive: &Path,
    asset_name: &str,
    staging: &Path,
    on_progress: &(dyn Fn(f64) + Sync),
) -> Result<(), String> {
    let error = match hydra_archive::seven_zip::extract(archive, staging, &|p| on_progress(p)) {
        Ok(_) => return Ok(()),
        Err(error) => error,
    };
    let is_appimage = asset_name.to_lowercase().ends_with(".appimage");
    if !cfg!(target_os = "linux") || !is_appimage {
        return Err(error);
    }
    log::warn!("7-Zip could not open {asset_name}, using its own extractor");
    let _ = fs::remove_dir_all(staging);
    fs::create_dir_all(staging).map_err(|e| e.to_string())?;
    // Only this user runs the downloaded AppImage, once, to unpack it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(archive, fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }
    extract_appimage_with_itself(archive, staging)
}

fn list_release_files(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => walk(&path, root, out),
                Ok(_) => {
                    if let Ok(relative) = path.strip_prefix(root) {
                        out.push(
                            relative
                                .components()
                                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                                .collect::<Vec<_>>()
                                .join("/"),
                        );
                    }
                }
                Err(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

struct Extracted {
    executable: PathBuf,
    files: Vec<String>,
}

fn extract_release(
    archive: &Path,
    asset_name: &str,
    install: &Path,
    port_name: &str,
    override_name: Option<&str>,
    platform: PortPlatform,
    on_progress: &(dyn Fn(f64) + Sync),
) -> Result<Extracted, InstallError> {
    let staging = PathBuf::from(format!("{}.partial", install.to_string_lossy()));
    let _ = fs::remove_dir_all(&staging);
    let failed = |e: String| InstallError(format!("install_failed: {e}"));
    let result = (|| {
        let bare = override_name.is_some_and(|o| {
            Path::new(asset_name)
                .file_name()
                .is_some_and(|n| n.to_string_lossy() == o)
        });
        if bare {
            fs::create_dir_all(&staging).map_err(|e| failed(e.to_string()))?;
            let name = Path::new(asset_name).file_name().unwrap_or_default();
            fs::copy(archive, staging.join(name)).map_err(|e| failed(e.to_string()))?;
        } else {
            extract_release_archive(archive, asset_name, &staging, on_progress).map_err(failed)?;
        }
        for _ in 0..MAX_NESTED_ARCHIVES {
            let Some(entry) = single_entry(&staging) else {
                break;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.file_type().is_ok_and(|t| t.is_file()) || !is_nested_archive(&name) {
                break;
            }
            hydra_archive::seven_zip::extract(&entry.path(), &staging, &|_| {}).map_err(failed)?;
            let _ = fs::remove_file(entry.path());
        }
        let root = match single_entry(&staging) {
            Some(e) if e.file_type().is_ok_and(|t| t.is_dir()) => e.path(),
            _ => staging.clone(),
        };
        restore_executable_bits(&root, 0);
        let executable = find_executable_for(&root, port_name, override_name, platform)
            .ok_or_else(|| InstallError("no_executable".into()))?;
        let files = list_release_files(&root);
        fs::create_dir_all(install).map_err(|e| failed(e.to_string()))?;
        copy_dir(&root, install).map_err(|e| failed(e.to_string()))?;
        Ok(Extracted {
            executable: install.join(executable.strip_prefix(&root).unwrap_or(&executable)),
            files,
        })
    })();
    let _ = fs::remove_dir_all(&staging);
    result
}

fn has_entries(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
}

/// A writable parent folder of the user's choice.
fn target_directory(
    db: &Db,
    r: &Ref,
    parent: Option<&str>,
    installed: bool,
    downloads: &Path,
) -> Result<PathBuf, InstallError> {
    let Some(parent) = parent.filter(|p| !installed && Path::new(p).is_absolute()) else {
        return Ok(install_directory(db, &r.slug, downloads));
    };
    let parent = Path::new(parent);
    let writable = fs::create_dir_all(parent).is_ok() && {
        let probe = parent.join(".hydra-write-test");
        let ok = fs::write(&probe, b"").is_ok();
        let _ = fs::remove_file(&probe);
        ok
    };
    if !writable {
        return Err(InstallError("install_folder_unwritable".into()));
    }
    Ok(parent.join(&r.slug))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionResult {
    pub ok: bool,
    pub reason: Option<String>,
    pub warning: Option<String>,
    /// The game version a port requires, with the warning
    /// "rom_update_required" (1.21).
    pub required_version: Option<String>,
    /// From [`check_rom`]: the picked PKG is an update (the PKG port).
    pub is_update: bool,
    /// Set when an update finished and the port started preparing again.
    pub preparing: bool,
    /// The game folder a picked file resolves to, for the folder ports.
    pub path: Option<String>,
    pub folder_missing: bool,
}

impl ActionResult {
    fn ok() -> Self {
        ActionResult {
            ok: true,
            ..Default::default()
        }
    }
    fn fail(reason: &str) -> Self {
        ActionResult {
            ok: false,
            reason: Some(reason.to_string()),
            ..Default::default()
        }
    }
}

/// The handles an install needs.
pub struct Ctx<'a> {
    pub db: &'a Arc<Db>,
    pub api: &'a Arc<HydraApi>,
    pub client: &'a reqwest::blocking::Client,
    pub downloads: &'a Path,
    pub temp: &'a Path,
}

fn file_key(file: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        file.to_lowercase()
    } else {
        file.to_string()
    }
}

fn merge_installed_files(
    previous: Option<&Marker>,
    extracted: Vec<String>,
    user_files: &HashSet<String>,
) -> Vec<String> {
    let mut files = previous
        .map(|m| m.installed_files.clone())
        .unwrap_or_default();
    let mut known: HashSet<String> = files.iter().map(|file| file_key(file)).collect();
    for file in extracted {
        let key = file_key(&file);
        if !user_files.contains(&key) && known.insert(key) {
            files.push(file);
        }
    }
    files
}

fn install_release(
    ctx: &Ctx,
    r: &Ref,
    parent: Option<&str>,
    installed: bool,
    archive: &mut Option<PathBuf>,
    install_dir: &mut Option<PathBuf>,
) -> Result<(), InstallError> {
    let dir = target_directory(ctx.db, r, parent, installed, ctx.downloads)?;
    if !installed {
        if let Some(conflict) = folder_conflict(ctx.db, &r.slug, &dir, ctx.downloads) {
            return Err(InstallError(conflict.into()));
        }
        if read_marker(&dir).is_some_and(|m| m.slug != r.slug) {
            return Err(InstallError("other_port".into()));
        }
    }
    *install_dir = Some(dir.clone());
    let mut release = fetch_release(ctx.api, r)?;
    let dev_asset = dev_release_file();
    if let Some(local) = &dev_asset {
        // the release as the API gives it, with this file's size and
        // hash (the checks below run on it)
        release.asset_size = fs::metadata(local).map(|m| m.len()).unwrap_or(0);
        release.asset_sha256 = sha256_file(local).ok();
    }
    let file_name = Path::new(&release.asset_name)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let path = ctx
        .temp
        .join(format!("hydra-recompilation-{}-{file_name}", r.slug));
    *archive = Some(path.clone());
    install_progress(
        &r.slug,
        "downloading",
        Some(0),
        Some(release.asset_size),
        None,
    );
    let on_progress = |loaded: u64, total: Option<u64>| {
        install_progress(
            &r.slug,
            "downloading",
            Some(loaded),
            Some(total.unwrap_or(release.asset_size)),
            None,
        )
    };
    match &dev_asset {
        Some(local) => copy_dev_release_file(local, &path, on_progress),
        None => {
            crate::retroarch::download_to_file(ctx.client, &release.asset_url, &path, on_progress)
                .map(|_| ())
        }
    }
    .map_err(|e| InstallError(format!("install_failed: {e}")))?;
    let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size != release.asset_size {
        return Err(InstallError(format!(
            "install_failed: unexpected size {size}"
        )));
    }
    if let Some(expected) = &release.asset_sha256
        && sha256_file(&path).ok().as_deref() != Some(expected.as_str())
    {
        return Err(InstallError("install_failed: checksum mismatch".into()));
    }
    install_progress(&r.slug, "extracting", Some(0), Some(100), None);
    let build_platform = if release.asset_os == "windows" {
        PortPlatform::Windows
    } else {
        PortPlatform::native()
    };
    let previous = read_marker(&dir).filter(|m| m.slug == r.slug);
    let adopts_folder = previous.is_none() && has_entries(&dir);
    let starts_empty = previous.is_none() && !adopts_folder;
    let user_files: HashSet<String> = match previous.as_ref() {
        Some(marker) if marker.is_linked() => {
            let recorded: HashSet<String> =
                marker.installed_files.iter().map(|f| file_key(f)).collect();
            list_release_files(&dir)
                .iter()
                .map(|file| file_key(file))
                .filter(|key| !recorded.contains(key))
                .collect()
        }
        None if adopts_folder => list_release_files(&dir)
            .iter()
            .map(|file| file_key(file))
            .collect(),
        _ => HashSet::new(),
    };
    let last_percent = std::sync::atomic::AtomicU64::new(0);
    let on_extract = |percent: f64| {
        let rounded = percent.floor().clamp(0.0, 100.0) as u64;
        if rounded > last_percent.load(std::sync::atomic::Ordering::SeqCst) {
            last_percent.store(rounded, std::sync::atomic::Ordering::SeqCst);
            install_progress(&r.slug, "extracting", Some(rounded), Some(100), None);
        }
    };
    let name = release
        .details
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&r.slug)
        .to_string();
    let extracted = extract_release(
        &path,
        &release.asset_name,
        &dir,
        &name,
        executable_override_for(&r.slug, build_platform).as_deref(),
        build_platform,
        &on_extract,
    )
    .inspect_err(|_| {
        if starts_empty {
            let _ = fs::remove_dir_all(&dir);
        }
    })?;
    let linked = adopts_folder || previous.as_ref().is_some_and(Marker::is_linked);
    let installed_files = merge_installed_files(previous.as_ref(), extracted.files, &user_files);
    let icon = release
        .details
        .get("iconUrl")
        .and_then(Value::as_str)
        .map(str::to_string);
    write_marker(
        &dir,
        &Marker {
            slug: r.slug.clone(),
            object_id: r.object_id.clone(),
            version: release.version.clone(),
            asset_name: release.asset_name.clone(),
            executable_path: Some(extracted.executable.to_string_lossy().into_owned()),
            installed_at: library_actions::now_iso(),
            name: Some(name.clone()),
            icon_url: Some(icon.clone()),
            linked,
            installed_files,
            verified: false,
        },
    )
    .map_err(|e| InstallError(format!("install_failed: {e}")))?;
    if !installed
        && parent.is_some_and(|p| Path::new(p).is_absolute())
        && let Some(chosen) = dir.parent()
    {
        let _ = ctx.db.put(
            keys::RECOMPILATION_LAST_PARENT,
            &chosen.to_string_lossy().into_owned(),
        );
    }
    let _ = ctx.db.put_in(
        keys::RECOMPILATION_INSTALLS,
        &r.slug,
        &dir.to_string_lossy().into_owned(),
    );
    add_disc(ctx.db, r, &dir, &name, icon.as_deref());
    Ok(())
}

/// Installs a port's release. Blocking: run it on a worker.
pub fn install(ctx: &Ctx, r: &Ref, parent: Option<&str>) -> ActionResult {
    if !claim(
        &INSTALLING,
        &r.slug,
        &[&INSTALLING, &UNINSTALLING, &UNLINKING, &LINKING_FOLDER],
    ) {
        return ActionResult::fail("already_installing");
    }
    let current = install_state(ctx.db, r, ctx.downloads);
    let mut archive: Option<PathBuf> = None;
    let mut install_dir: Option<PathBuf> = None;
    let mut preparing = false;
    let result = if is_port_running(r, current.executable_path.as_deref()) {
        set_remove(&INSTALLING, &r.slug);
        return ActionResult::fail("running");
    } else {
        install_release(
            ctx,
            r,
            parent,
            current.installed,
            &mut archive,
            &mut install_dir,
        )
    };
    if let Some(path) = &archive {
        let _ = fs::remove_file(path);
    }
    let result = match result {
        Ok(()) => {
            preparing = should_prepare_after_update(ctx.db, r, ctx.downloads);
            ActionResult::ok()
        }
        Err(InstallError(reason)) => {
            log::error!("Failed to install recompilation {}: {reason}", r.slug);
            let code = reason
                .split(':')
                .next()
                .unwrap_or("install_failed")
                .to_string();
            ActionResult::fail(match code.as_str() {
                "no_release_file"
                | "no_executable"
                | "install_folder_unwritable"
                | "other_port"
                | "shared_folder"
                | "invalid_folder" => &code,
                _ => "install_failed",
            })
        }
    };
    if preparing {
        set_insert(&LAUNCHING, &r.slug);
    }
    set_remove(&INSTALLING, &r.slug);
    if result.ok {
        install_progress(&r.slug, "done", None, None, None);
    } else {
        install_progress(&r.slug, "error", None, None, result.reason.clone());
    }
    if preparing && let Some(dir) = install_dir {
        // the preparation runs on its own thread: the reply goes out now,
        // the preparation reports through its progress events (LAUNCHING,
        // set above, keeps Play out until it ends)
        let (db, api, r, downloads) = (
            ctx.db.clone(),
            ctx.api.clone(),
            r.clone(),
            ctx.downloads.to_path_buf(),
        );
        std::thread::spawn(move || {
            let _ = run_preparation(&db, Some(&api), &r, &dir, &downloads);
        });
        return ActionResult {
            preparing: true,
            ..result
        };
    }
    result
}

type DetailsCache = HashMap<String, (Instant, Option<Value>)>;

static DETAILS: Mutex<Option<DetailsCache>> = Mutex::new(None);

fn details_quietly(api: &HydraApi, r: &Ref) -> Option<Value> {
    let key = format!("{}:{}", r.object_id, r.slug);
    if let Some((at, found)) = DETAILS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|m| m.get(&key).cloned())
        && at.elapsed() < DETAILS_CACHE
    {
        return found;
    }
    let found = api.get(&r.api_path(), &[], Options::public()).ok();
    DETAILS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(key, (Instant::now(), found.clone()));
    found
}

fn link_platforms(details: Option<&Value>) -> Vec<PortPlatform> {
    let native = PortPlatform::native();
    let systems: Vec<&str> = details
        .and_then(|d| d.get("systems"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let windows_only =
        details.is_some() && systems.contains(&"windows") && !systems.contains(&"linux");
    if native == PortPlatform::Linux && windows_only {
        vec![PortPlatform::Linux, PortPlatform::Windows]
    } else {
        vec![native]
    }
}

pub fn warm_folder_check(ctx: &Ctx, r: &Ref) {
    let details = details_quietly(ctx.api, r);
    let name = details
        .as_ref()
        .and_then(|d| d.get("name"))
        .and_then(Value::as_str)
        .unwrap_or(&r.slug)
        .to_string();
    crate::recompilation_folder_check::warm_folder_check(
        ctx.api,
        ctx.client,
        r,
        &name,
        &link_platforms(details.as_ref()),
    );
}

fn comparable(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    comparable_path(&absolute.components().collect::<PathBuf>())
}

fn is_same_or_inside(parent: &Path, child: &Path) -> bool {
    let (parent, child) = (comparable(parent), comparable(child));
    parent == child || is_inside(&child, &parent)
}

fn home_folder() -> Option<PathBuf> {
    ["HOME", "USERPROFILE"]
        .into_iter()
        .find_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

#[cfg(unix)]
fn is_mount_point(directory: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let device = |path: &Path| fs::metadata(path).map(|m| m.dev()).ok();
    match (device(directory), directory.parent().and_then(device)) {
        (Some(own), Some(parent)) => own != parent,
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_mount_point(_directory: &Path) -> bool {
    false
}

fn folder_conflict(
    db: &Db,
    slug: &str,
    directory: &Path,
    downloads: &Path,
) -> Option<&'static str> {
    if directory.parent().is_none() || is_mount_point(directory) {
        return Some("invalid_folder");
    }
    if default_parents(downloads)
        .iter()
        .any(|parent| is_same_or_inside(directory, parent))
        || home_folder().is_some_and(|home| is_same_or_inside(directory, &home))
    {
        return Some("shared_folder");
    }
    let others = db
        .entries::<String>(keys::RECOMPILATION_INSTALLS)
        .unwrap_or_default();
    others
        .into_iter()
        .filter(|(other, _)| other != slug)
        .any(|(_, other)| {
            let other = PathBuf::from(other);
            is_same_or_inside(&other, directory) || is_same_or_inside(directory, &other)
        })
        .then_some("other_port")
}

fn link_blocker(ctx: &Ctx, r: &Ref, directory: &Path) -> Option<&'static str> {
    if let Some(conflict) = folder_conflict(ctx.db, &r.slug, directory, ctx.downloads) {
        return Some(conflict);
    }
    if is_busy(&r.slug) {
        return Some("already_installing");
    }
    let current = install_state(ctx.db, r, ctx.downloads);
    if current
        .install_path
        .as_deref()
        .is_some_and(|path| comparable(Path::new(path)) != comparable(directory))
    {
        return Some("already_installed");
    }
    is_port_running(r, current.executable_path.as_deref()).then_some("running")
}

fn linked_marker(
    ctx: &Ctx,
    r: &Ref,
    directory: &Path,
    force: bool,
) -> Result<Marker, &'static str> {
    let details = details_quietly(ctx.api, r);
    let port_name = details
        .as_ref()
        .and_then(|d| d.get("name"))
        .and_then(Value::as_str)
        .unwrap_or(&r.slug)
        .to_string();
    let platforms = link_platforms(details.as_ref());
    let check = crate::recompilation_folder_check::check_picked_folder(
        ctx.api, ctx.client, r, directory, &port_name, &platforms,
    );
    if !check.fits && !force {
        return Err("doesnt_look_right");
    }
    let executable = check
        .executable
        .or_else(|| {
            platforms.iter().find_map(|&platform| {
                find_executable_for(
                    directory,
                    &port_name,
                    executable_override_for(&r.slug, platform).as_deref(),
                    platform,
                )
            })
        })
        .ok_or("no_executable")?;
    Ok(Marker {
        slug: r.slug.clone(),
        object_id: r.object_id.clone(),
        version: String::new(),
        asset_name: String::new(),
        executable_path: Some(executable.to_string_lossy().into_owned()),
        installed_at: library_actions::now_iso(),
        name: details
            .as_ref()
            .and_then(|d| d.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string),
        icon_url: Some(
            details
                .as_ref()
                .and_then(|d| d.get("iconUrl"))
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
        linked: true,
        installed_files: Vec::new(),
        verified: check.fits,
    })
}

fn identify_linked_version(api: Arc<HydraApi>, r: Ref, install: PathBuf, executable: PathBuf) {
    if set_has(&IDENTIFYING, &r.slug) {
        return;
    }
    set_insert(&IDENTIFYING, &r.slug);
    install_progress(&r.slug, "identifying", Some(0), Some(1), None);
    std::thread::Builder::new()
        .name("recompilation-identify".into())
        .spawn(move || {
            let client = hydra_store_client();
            let platform = if proton::runs_through_proton(Some(&executable.to_string_lossy())) {
                PortPlatform::Windows
            } else {
                PortPlatform::native()
            };
            let version = crate::recompilation_folder_check::identify_folder_version(
                &api,
                &client,
                &r,
                &executable,
                platform,
                &|loaded, total| {
                    install_progress(&r.slug, "identifying", Some(loaded), Some(total), None)
                },
            );
            if let Some(version) = version
                && let Some(current) = read_marker(&install).filter(|m| m.slug == r.slug)
                && current.version.is_empty()
            {
                let _ = write_marker(
                    &install,
                    &Marker {
                        version,
                        verified: true,
                        ..current
                    },
                );
            }
            set_remove(&IDENTIFYING, &r.slug);
            install_progress(&r.slug, "changed", None, None, None);
        })
        .ok();
}

fn hydra_store_client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .user_agent("Hydra")
        .build()
        .unwrap_or_default()
}

fn link_installed(db: &Db, api: &HydraApi, r: &Ref, install: &Path, marker: &Marker) {
    if set_has(&LINKING, &r.slug) {
        return;
    }
    set_insert(&LINKING, &r.slug);
    if read_marker(install).is_some_and(|m| m.slug == r.slug) {
        if saved_install_directory(db, &r.slug).as_deref() != Some(install) {
            let _ = db.put_in(
                keys::RECOMPILATION_INSTALLS,
                &r.slug,
                &install.to_string_lossy().into_owned(),
            );
        }
        add_base_game_if_missing(db, api, r);
        let (name, icon) = disc_info(api, r, install, marker);
        add_disc(db, r, install, &name, icon.as_deref());
    }
    set_remove(&LINKING, &r.slug);
}

pub fn refresh_linked(ctx: &Ctx, r: &Ref) {
    let install = install_directory(ctx.db, &r.slug, ctx.downloads);
    let Some(marker) = read_marker(&install).filter(|m| m.slug == r.slug) else {
        return;
    };
    if set_has(&INSTALLING, &r.slug) {
        return;
    }
    link_installed(ctx.db, ctx.api, r, &install, &marker);
    if marker.is_linked()
        && marker.version.is_empty()
        && let Some(executable) = marker.executable_path.clone()
    {
        let first = {
            let mut rechecks = VERSION_RECHECKS
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            rechecks
                .get_or_insert_with(HashSet::new)
                .insert(r.slug.clone())
        };
        if first {
            identify_linked_version(
                ctx.api.clone(),
                r.clone(),
                install,
                PathBuf::from(executable),
            );
        }
    }
}

fn relocated_executable(
    ctx: &Ctx,
    r: &Ref,
    directory: &Path,
    current: Option<&str>,
) -> Option<PathBuf> {
    if let Some(current) = current.map(PathBuf::from)
        && current.is_file()
        && is_inside_directory(&current, directory)
    {
        return Some(current);
    }
    let details = details_quietly(ctx.api, r);
    let port_name = details
        .as_ref()
        .and_then(|d| d.get("name"))
        .and_then(Value::as_str)
        .unwrap_or(&r.slug)
        .to_string();
    link_platforms(details.as_ref())
        .iter()
        .find_map(|&platform| {
            find_executable_for(
                directory,
                &port_name,
                executable_override_for(&r.slug, platform).as_deref(),
                platform,
            )
        })
}

fn relinked_marker(existing: Marker, r: &Ref, executable: &Path) -> Marker {
    Marker {
        object_id: r.object_id.clone(),
        executable_path: Some(executable.to_string_lossy().into_owned()),
        linked: true,
        ..existing
    }
}

pub fn link_folder(ctx: &Ctx, r: &Ref, picked: &Path, force: bool) -> ActionResult {
    if !claim(
        &LINKING_FOLDER,
        &r.slug,
        &[&LINKING_FOLDER, &INSTALLING, &UNINSTALLING, &UNLINKING],
    ) {
        return ActionResult::fail("already_installing");
    }
    let result = link_claimed_folder(ctx, r, picked, force);
    set_remove(&LINKING_FOLDER, &r.slug);
    result
}

fn link_claimed_folder(ctx: &Ctx, r: &Ref, picked: &Path, force: bool) -> ActionResult {
    if !picked.is_absolute() || !picked.is_dir() {
        return ActionResult::fail("invalid_folder");
    }
    let directory = crate::recompilation_folder_check::resolve_picked_folder(picked);
    if let Some(blocker) = link_blocker(ctx, r, &directory) {
        return ActionResult::fail(blocker);
    }
    let existing = read_marker(&directory);
    if existing.as_ref().is_some_and(|m| m.slug != r.slug) {
        return ActionResult::fail("other_port");
    }
    let marker = match existing {
        Some(existing) => {
            let Some(executable) =
                relocated_executable(ctx, r, &directory, existing.executable_path.as_deref())
            else {
                return ActionResult::fail("no_executable");
            };
            relinked_marker(existing, r, &executable)
        }
        None => match linked_marker(ctx, r, &directory, force) {
            Ok(marker) => marker,
            Err(reason) => return ActionResult::fail(reason),
        },
    };
    if write_marker(&directory, &marker).is_err() {
        return ActionResult::fail("install_folder_unwritable");
    }
    let _ = ctx.db.put_in(
        keys::RECOMPILATION_INSTALLS,
        &r.slug,
        &directory.to_string_lossy().into_owned(),
    );
    base_game(ctx.db, ctx.api, r);
    link_installed(ctx.db, ctx.api, r, &directory, &marker);
    install_progress(&r.slug, "done", None, None, None);
    if marker.version.is_empty()
        && let Some(executable) = marker.executable_path.clone()
    {
        VERSION_RECHECKS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashSet::new)
            .insert(r.slug.clone());
        identify_linked_version(
            ctx.api.clone(),
            r.clone(),
            directory,
            PathBuf::from(executable),
        );
    }
    ActionResult::ok()
}

const HYDRA_TRACKING_FILES: [&str; 2] = [INSTALL_MARKER_FILE, ROM_CHOICE_FILE];

fn remove_hydra_files(directory: &Path, with_rom: bool) -> std::io::Result<()> {
    let mut names: Vec<&str> = HYDRA_TRACKING_FILES.to_vec();
    if with_rom {
        names.push(EXTRACTED_ROM_FOLDER);
    }
    for name in names {
        let path = directory.join(name);
        let result = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        match result {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

fn resolve_installed_files(directory: &Path, files: &[String]) -> Vec<PathBuf> {
    let real_directory = fs::canonicalize(directory).ok();
    files
        .iter()
        .filter_map(|file| {
            let relative = Path::new(file);
            if relative.is_absolute()
                || relative
                    .components()
                    .any(|c| !matches!(c, std::path::Component::Normal(_)))
            {
                return None;
            }
            let full = directory.join(relative);
            (is_inside(&full, directory) && parent_is_inside(&full, real_directory.as_deref()))
                .then_some(full)
        })
        .collect()
}

fn parent_is_inside(file: &Path, real_directory: Option<&Path>) -> bool {
    let Some(real_directory) = real_directory else {
        return false;
    };
    file.parent()
        .and_then(|parent| fs::canonicalize(parent).ok())
        .is_some_and(|parent| parent == real_directory || is_inside(&parent, real_directory))
}

fn remove_empty_folders(directory: &Path, files: &[PathBuf]) {
    let mut folders: Vec<PathBuf> = Vec::new();
    for file in files {
        let mut folder = file.parent();
        while let Some(current) = folder {
            if current == directory || !is_inside(current, directory) {
                break;
            }
            if !folders.iter().any(|f| f == current) {
                folders.push(current.to_path_buf());
            }
            folder = current.parent();
        }
    }
    folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
    for folder in folders {
        let _ = fs::remove_dir(&folder);
    }
}

fn remaining_installed_files(installed: &[String], dir: &Path, failed: &[PathBuf]) -> Vec<String> {
    installed
        .iter()
        .filter(|file| failed.iter().any(|f| *f == dir.join(file)))
        .cloned()
        .collect()
}

fn delete_with_progress(files: &[PathBuf], on_progress: &dyn Fn(u64, u64)) -> Vec<PathBuf> {
    let total = files.len() as u64;
    on_progress(0, total.max(1));
    let mut last_percent = None;
    let mut failed = Vec::new();
    for (index, file) in files.iter().enumerate() {
        if let Err(error) = fs::remove_file(file)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            failed.push(file.clone());
        }
        let deleted = index as u64 + 1;
        let percent = deleted * 100 / total.max(1);
        if last_percent != Some(percent) {
            last_percent = Some(percent);
            on_progress(deleted, total);
        }
    }
    failed
}

fn list_all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        match entry.file_type() {
            Ok(t) if t.is_dir() => list_all_files(&entry.path(), out),
            Ok(_) => out.push(entry.path()),
            Err(_) => {}
        }
    }
}

fn remove_install_folder(dir: &Path, on_progress: &dyn Fn(u64, u64)) -> std::io::Result<()> {
    let marker = dir.join(INSTALL_MARKER_FILE);
    let mut files = Vec::new();
    list_all_files(dir, &mut files);
    files.retain(|file| *file != marker);
    let _ = delete_with_progress(&files, on_progress);
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path == marker {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path).or_else(|e| fs::remove_dir(&path).map_err(|_| e))?;
        }
    }
    fs::remove_file(&marker).or_else(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(e)
        }
    })?;
    let _ = fs::remove_dir(dir);
    Ok(())
}

fn forget_missing_folder(db: &Db, r: &Ref) -> ActionResult {
    if set_has(&INSTALLING, &r.slug) || set_has(&UNINSTALLING, &r.slug) {
        return ActionResult::fail("already_installing");
    }
    let _ = db.delete_in(keys::RECOMPILATION_INSTALLS, &r.slug);
    remove_disc(db, r);
    install_progress(&r.slug, "uninstalled", None, None, None);
    ActionResult {
        folder_missing: true,
        ..ActionResult::ok()
    }
}

pub fn uninstall(db: &Db, r: &Ref, downloads: &Path) -> ActionResult {
    let dir = install_directory(db, &r.slug, downloads);
    let Some(marker) = read_marker(&dir).filter(|m| m.slug == r.slug) else {
        if is_folder_missing(db, &r.slug) {
            return forget_missing_folder(db, r);
        }
        remove_disc(db, r);
        return ActionResult::fail("not_installed");
    };
    if is_busy(&r.slug) {
        return ActionResult::fail("already_installing");
    }
    if is_port_running(r, marker.executable_path.as_deref()) {
        return ActionResult::fail("running");
    }
    if !claim(
        &UNINSTALLING,
        &r.slug,
        &[
            &INSTALLING,
            &UNINSTALLING,
            &UNLINKING,
            &LAUNCHING,
            &PREPARING,
        ],
    ) {
        return ActionResult::fail("already_installing");
    }
    let on_progress = |loaded: u64, total: u64| {
        install_progress(&r.slug, "uninstalling", Some(loaded), Some(total), None)
    };
    let result = if marker.is_linked() {
        let files = resolve_installed_files(&dir, &marker.installed_files);
        let failed = delete_with_progress(&files, &on_progress);
        remove_empty_folders(&dir, &files);
        if failed.is_empty() {
            remove_hydra_files(&dir, true)
        } else {
            let remaining = remaining_installed_files(&marker.installed_files, &dir, &failed);
            let _ = write_marker(
                &dir,
                &Marker {
                    installed_files: remaining,
                    ..marker.clone()
                },
            );
            Err(std::io::Error::other(format!(
                "{} files could not be deleted",
                failed.len()
            )))
        }
    } else {
        remove_install_folder(&dir, &on_progress)
    };
    set_remove(&UNINSTALLING, &r.slug);
    if let Err(e) = result {
        log::error!("Failed to uninstall {}: {e}", r.slug);
        install_progress(&r.slug, "uninstalled", None, None, None);
        return ActionResult::fail("uninstall_failed");
    }
    let _ = db.delete_in(keys::RECOMPILATION_INSTALLS, &r.slug);
    remove_disc(db, r);
    install_progress(&r.slug, "uninstalled", None, None, None);
    ActionResult::ok()
}

pub fn unlink(db: &Db, r: &Ref, downloads: &Path) -> ActionResult {
    let dir = install_directory(db, &r.slug, downloads);
    let Some(marker) = read_marker(&dir).filter(|m| m.slug == r.slug && m.is_linked()) else {
        if is_folder_missing(db, &r.slug) {
            return forget_missing_folder(db, r);
        }
        return ActionResult::fail("not_linked");
    };
    if is_port_running(r, marker.executable_path.as_deref()) {
        return ActionResult::fail("running");
    }
    if !claim(
        &UNLINKING,
        &r.slug,
        &[
            &INSTALLING,
            &UNINSTALLING,
            &UNLINKING,
            &LAUNCHING,
            &PREPARING,
        ],
    ) {
        return ActionResult::fail("already_installing");
    }
    let removed = remove_hydra_files(&dir, false);
    set_remove(&UNLINKING, &r.slug);
    if let Err(e) = removed {
        log::error!("Failed to unlink {}: {e}", r.slug);
        return ActionResult::fail("uninstall_failed");
    }
    let _ = db.delete_in(keys::RECOMPILATION_INSTALLS, &r.slug);
    remove_disc(db, r);
    install_progress(&r.slug, "uninstalled", None, None, None);
    ActionResult::ok()
}

// ---- discs

fn update_discs(
    db: &Db,
    object_id: &str,
    update: impl FnOnce(Vec<Value>) -> Option<Vec<Value>>,
) -> bool {
    let key = keys::game("launchbox", object_id);
    let Some(game) = db.get_in::<Map<String, Value>>(keys::GAMES, &key) else {
        return false;
    };
    let discs = game
        .get("discs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let Some(discs) = update(discs) else {
        return false;
    };
    let previous = game
        .get("selectedDiscPath")
        .and_then(Value::as_str)
        .map(str::to_string);
    let removed = previous.as_deref().is_some_and(|p| {
        !discs
            .iter()
            .any(|d| d.get("path").and_then(Value::as_str) == Some(p))
    });
    let fallback = if crate::known::platform_to_retroarch_platform(
        game.get("platform").and_then(Value::as_str),
    )
    .is_some()
    {
        Value::Null
    } else {
        discs
            .first()
            .and_then(|d| d.get("path"))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let mut next = game.clone();
    next.insert("discs".into(), Value::Array(discs));
    if removed {
        next.insert("selectedDiscPath".into(), fallback);
    }
    db.put_in(keys::GAMES, &key, &next).is_ok()
}

pub fn add_disc(db: &Db, r: &Ref, install: &Path, name: &str, icon: Option<&str>) {
    let path = install.to_string_lossy().into_owned();
    let disc = json!({ "path": path, "label": name, "fileName": name, "recompilationSlug": r.slug, "iconUrl": icon });
    let changed = update_discs(db, &r.object_id, |discs| {
        let same = discs
            .iter()
            .find(|d| d.get("recompilationSlug").and_then(Value::as_str) == Some(r.slug.as_str()))
            .is_some_and(|d| {
                d.get("path") == disc.get("path")
                    && d.get("label") == disc.get("label")
                    && d.get("iconUrl").cloned().unwrap_or(Value::Null) == disc["iconUrl"]
            });
        if same {
            return None;
        }
        let mut others: Vec<Value> = discs
            .into_iter()
            .filter(|d| d.get("recompilationSlug").and_then(Value::as_str) != Some(r.slug.as_str()))
            .collect();
        others.push(disc.clone());
        Some(others)
    });
    if changed {
        emit(Event::Library);
    }
}

pub fn remove_disc(db: &Db, r: &Ref) {
    let changed = update_discs(db, &r.object_id, |discs| {
        discs
            .iter()
            .any(|d| d.get("recompilationSlug").and_then(Value::as_str) == Some(r.slug.as_str()))
            .then(|| {
                discs
                    .into_iter()
                    .filter(|d| {
                        d.get("recompilationSlug").and_then(Value::as_str) != Some(r.slug.as_str())
                    })
                    .collect()
            })
    });
    if changed {
        emit(Event::Library);
    }
}

fn disc_info(api: &HydraApi, r: &Ref, dir: &Path, marker: &Marker) -> (String, Option<String>) {
    if let Some(name) = &marker.name {
        return (name.clone(), marker.icon_url.clone().flatten());
    }
    match api.get(&r.api_path(), &[], Options::public()) {
        Ok(details) => {
            let name = details
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&r.slug)
                .to_string();
            let icon = details
                .get("iconUrl")
                .and_then(Value::as_str)
                .map(str::to_string);
            if !is_busy(&r.slug)
                && let Some(current) = read_marker(dir).filter(|m| m.slug == r.slug)
            {
                let _ = write_marker(
                    dir,
                    &Marker {
                        name: Some(name.clone()),
                        icon_url: Some(icon.clone()),
                        ..current
                    },
                );
            }
            (name, icon)
        }
        Err(_) => (r.slug.clone(), None),
    }
}

fn add_base_game_if_missing(db: &Db, api: &HydraApi, r: &Ref) {
    if db
        .get_in::<Map<String, Value>>(keys::GAMES, &r.base_key())
        .is_none()
    {
        base_game(db, api, r);
    }
}

fn adopt_default_installs(db: &Db, downloads: &Path) {
    for parent in default_parents(downloads) {
        let Ok(entries) = fs::read_dir(&parent) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if db
                .get_in::<String>(keys::RECOMPILATION_INSTALLS, &name)
                .is_some()
            {
                continue;
            }
            let dir = entry.path();
            if has_marker_of(&dir, &name) {
                let _ = db.put_in(
                    keys::RECOMPILATION_INSTALLS,
                    &name,
                    &dir.to_string_lossy().into_owned(),
                );
            }
        }
    }
}

pub fn link_ports_of_game(db: &Db, api: &HydraApi, object_id: &str) {
    for (slug, dir) in db
        .entries::<String>(keys::RECOMPILATION_INSTALLS)
        .unwrap_or_default()
    {
        let dir = PathBuf::from(dir);
        let Some(marker) = read_marker(&dir).filter(|m| m.slug == slug && m.object_id == object_id)
        else {
            continue;
        };
        let r = Ref {
            object_id: object_id.to_string(),
            slug,
        };
        let (name, icon) = disc_info(api, &r, &dir, &marker);
        add_disc(db, &r, &dir, &name, icon.as_deref());
    }
}

/// Installed ports get their disc back, removed ones lose it (unless their
/// drive is just unreachable).
pub fn reconcile_discs(db: &Db, api: &HydraApi, downloads: &Path) {
    adopt_default_installs(db, downloads);
    let mut installed: HashMap<String, Ref> = HashMap::new();
    let mut unreachable: HashSet<String> = HashSet::new();
    for (slug, dir) in db
        .entries::<String>(keys::RECOMPILATION_INSTALLS)
        .unwrap_or_default()
    {
        let dir = PathBuf::from(dir);
        let Some(marker) = read_marker(&dir).filter(|m| m.slug == slug) else {
            if !dir.parent().is_some_and(Path::exists) {
                unreachable.insert(slug);
            }
            continue;
        };
        let r = Ref {
            object_id: marker.object_id.clone(),
            slug: slug.clone(),
        };
        add_base_game_if_missing(db, api, &r);
        let (name, icon) = disc_info(api, &r, &dir, &marker);
        add_disc(db, &r, &dir, &name, icon.as_deref());
        installed.insert(slug, r);
    }
    for game in db.values::<Value>(keys::GAMES).unwrap_or_default() {
        if game.get("shop").and_then(Value::as_str) != Some("launchbox") {
            continue;
        }
        let object_id = game
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        for disc in game
            .get("discs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let Some(slug) = disc.get("recompilationSlug").and_then(Value::as_str) else {
                continue;
            };
            if unreachable.contains(slug)
                || installed
                    .get(slug)
                    .is_some_and(|r| r.object_id == object_id)
            {
                continue;
            }
            remove_disc(
                db,
                &Ref {
                    object_id: object_id.clone(),
                    slug: slug.to_string(),
                },
            );
        }
    }
}

// ---- ROMs

/// The `.hydra-recompilation-rom.json` choice, its keys in the order
/// [`set_rom`] writes them (preparedFrom, preparedTarget, preparedVersion,
/// launched, source, path, checkedFrom).
#[derive(Clone, Debug, Default, serde::Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RomChoice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prepared_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prepared_target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prepared_version: Option<String>,
    #[serde(default)]
    launched: bool,
    source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checked_from: Option<String>,
}

fn read_choice(install: &Path) -> Option<RomChoice> {
    let choice: RomChoice =
        serde_json::from_str(&fs::read_to_string(install.join(ROM_CHOICE_FILE)).ok()?).ok()?;
    (choice.source == "library" || choice.source == "file").then_some(choice)
}

fn write_choice(install: &Path, choice: &RomChoice) -> std::io::Result<()> {
    fs::create_dir_all(install)?;
    fs::write(
        install.join(ROM_CHOICE_FILE),
        serde_json::to_string_pretty(choice).unwrap_or_default(),
    )
}

fn has_extension(path: &str, extensions: &[String]) -> bool {
    let ext = Path::new(path)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    extensions.iter().any(|e| *e == ext)
}

fn is_archive(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    ARCHIVE_EXTENSIONS.contains(&ext.as_str())
}

fn is_file(path: Option<&str>) -> bool {
    path.is_some_and(|p| Path::new(p).is_file())
}

/// The port takes a game folder (a PS4 dump).
fn is_folder_rom(meta: &RomMeta) -> bool {
    !meta.folder.is_empty()
}

/// The shared reader returns values as SKUs ("CUSA-01623", "0109" for "01.09");
/// compared without the separators.
fn to_param_sfo_key(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// A key of the folder's `sce_sys/param.sfo`.
fn read_param_sfo_key(directory: &Path, key: &str) -> Option<String> {
    crate::param_sfo::read_value(&directory.join("sce_sys").join("param.sfo"), key)
        .map(|v| to_param_sfo_key(&v))
}

fn read_title_id(directory: &Path) -> Option<String> {
    read_param_sfo_key(directory, "TITLE_ID")
}

/// A PS4 game folder is a version the port runs, when the port lists them.
fn is_supported_game_version(directory: &Path, meta: &RomMeta) -> bool {
    if meta.app_versions.is_empty() {
        return true;
    }
    read_param_sfo_key(directory, "APP_VER").is_some_and(|version| {
        meta.app_versions
            .iter()
            .any(|v| to_param_sfo_key(v) == version)
    })
}

/// A game kept as a folder holds every file the port needs.
fn has_game_files(directory: Option<&str>, meta: &RomMeta) -> bool {
    let Some(directory) = directory.map(Path::new).filter(|d| d.is_dir()) else {
        return false;
    };
    meta.folder.iter().all(|file| {
        file.split('/')
            .fold(directory.to_path_buf(), |path, part| path.join(part))
            .is_file()
    })
}

/// When the port lists game IDs, the folder must be one of those games.
fn is_port_game(directory: &Path, meta: &RomMeta) -> bool {
    meta.title_ids.is_empty()
        || read_title_id(directory).is_some_and(|id| meta.title_ids.contains(&id))
}

fn is_game_folder(directory: Option<&str>, meta: &RomMeta) -> bool {
    has_game_files(directory, meta) && directory.is_some_and(|d| is_port_game(Path::new(d), meta))
}

/// The folder ports take the game's own eboot.bin too, and keep its folder.
fn to_game_folder(rom_path: &str) -> String {
    let path = Path::new(rom_path);
    let is_eboot = path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("eboot.bin"));
    match path.parent().filter(|_| is_eboot) {
        Some(parent) => parent.to_string_lossy().into_owned(),
        None => rom_path.to_string(),
    }
}

/// The game folder, or the ROM file.
fn rom_exists(rom_path: Option<&str>, meta: &RomMeta) -> bool {
    if is_folder_rom(meta) {
        is_game_folder(rom_path, meta)
    } else {
        is_file(rom_path)
    }
}

fn find_game_folder(directory: &Path, meta: &RomMeta, depth: usize) -> Option<PathBuf> {
    find_game_folder_within(directory, meta, depth, ROM_SCAN_DEPTH)
}

fn find_rom_in_folder(dir: &Path, extensions: &[String], depth: usize) -> Option<(PathBuf, u64)> {
    if depth > ROM_SCAN_DEPTH {
        return None;
    }
    let mut best: Option<(PathBuf, u64)> = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let candidate = match entry.file_type() {
            Ok(t) if t.is_dir() => find_rom_in_folder(&path, extensions, depth + 1),
            Ok(t) if t.is_file() && has_extension(&path.to_string_lossy(), extensions) => Some((
                path.clone(),
                fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
            )),
            _ => None,
        };
        if let Some(c) = candidate
            && best.as_ref().is_none_or(|b| c.1 > b.1)
        {
            best = Some(c);
        }
    }
    best
}

/// The ROM in a finished download (a folder port's game folder, a ROM file or
/// an archive).
fn downloaded_rom_path(download: &Value, kind: &RomMeta) -> Option<String> {
    let folder = download
        .get("folderName")
        .and_then(Value::as_str)
        .filter(|f| !f.is_empty())?;
    let base = download.get("downloadPath").and_then(Value::as_str)?;
    let downloaded = Path::new(base).join(folder);
    if is_folder_rom(kind) {
        return find_game_folder(&downloaded, kind, 0).map(|p| p.to_string_lossy().into_owned());
    }
    let extensions = &kind.extensions;
    let text = downloaded.to_string_lossy().into_owned();
    if downloaded.is_file() {
        return (has_extension(&text, extensions) || is_archive(&text)).then_some(text);
    }
    find_rom_in_folder(&downloaded, extensions, 0)
        .map(|(found, _)| found.to_string_lossy().into_owned())
}

fn find_disc_rom(disc: &str, kind: &RomMeta) -> Option<String> {
    if is_folder_rom(kind) {
        let folder = to_game_folder(disc);
        if is_game_folder(Some(&folder), kind) {
            return Some(folder);
        }
        let folder = PathBuf::from(&folder);
        return folder
            .is_dir()
            .then(|| find_game_folder(&folder, kind, 0))
            .flatten()
            .map(|p| p.to_string_lossy().into_owned());
    }
    if has_extension(disc, &kind.extensions) && Path::new(disc).is_file() {
        return Some(disc.to_string());
    }
    let dir = Path::new(disc);
    dir.is_dir()
        .then(|| find_rom_in_folder(dir, &kind.extensions, 0))
        .flatten()
        .map(|(found, _)| found.to_string_lossy().into_owned())
}

fn emulator_rom_folders(db: &Db, is_folder: bool, extensions: &[String]) -> Vec<PathBuf> {
    let wanted: Vec<String> = extensions
        .iter()
        .map(|e| format!(".{}", e.trim_start_matches('.').to_lowercase()))
        .collect();
    let fits = |known: &[&str]| known.iter().any(|k| wanted.iter().any(|w| w == k));
    let mut folders: Vec<PathBuf> = Vec::new();
    if !is_folder
        && crate::known::RETROARCH_PLATFORMS
            .iter()
            .any(|p| fits(crate::known::platform_rom_extensions(p)))
    {
        folders.extend(
            crate::config::get_retroarch_config(db)
                .rom_folders
                .iter()
                .map(|f| PathBuf::from(&f.path)),
        );
    }
    for known in &crate::known::KNOWN_BINARIES {
        let matches = if is_folder {
            known.system == "ps4"
        } else {
            fits(known.rom_extensions)
        };
        if matches {
            folders.extend(
                crate::config::get_emulator_config(db, known.system)
                    .rom_folders
                    .iter()
                    .map(|f| PathBuf::from(&f.path)),
            );
        }
    }
    folders
}

fn rom_search_roots(db: &Db, kind: &RomMeta, downloads: &Path) -> Vec<PathBuf> {
    let configs = crate::config::get_all_emulator_configs(db);
    let mut roots = emulator_rom_folders(db, is_folder_rom(kind), &kind.extensions);
    roots.extend(
        configs
            .values()
            .flat_map(|c| c.rom_folders.iter().map(|f| PathBuf::from(&f.path))),
    );
    roots.extend(
        crate::config::get_retroarch_config(db)
            .rom_folders
            .iter()
            .map(|f| PathBuf::from(&f.path)),
    );
    if is_folder_rom(kind) {
        let ps4 = configs
            .get("ps4")
            .and_then(|c| c.executable().map(str::to_string));
        roots.extend(
            crate::shadps4::read_install_dirs(ps4.as_deref())
                .into_iter()
                .map(PathBuf::from),
        );
    }
    roots.push(downloads.to_path_buf());
    let mut seen = HashSet::new();
    roots
        .into_iter()
        .filter(|root| !root.as_os_str().is_empty())
        .filter(|root| seen.insert(comparable_path(root)))
        .collect()
}

fn hash_rom_file(path: &Path) -> Option<Vec<String>> {
    use sha1::Digest;
    let mut file = fs::File::open(path).ok()?;
    let mut raw = sha1::Sha1::new(); // NOSONAR
    let mut swapped: Option<(sha1::Sha1, usize)> = None;
    let mut headerless: Option<sha1::Sha1> = None;
    let mut checked = false;
    let mut pending: Vec<u8> = Vec::new();
    let mut buffer = vec![0u8; READ_BUFFER_BYTES];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        let chunk = &buffer[..read];
        raw.update(chunk);
        if !checked {
            checked = true;
            if chunk.len() >= 4 {
                let header = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                swapped = match header {
                    0x3780_4012 => Some((sha1::Sha1::new(), 2)), // NOSONAR
                    0x4012_3780 => Some((sha1::Sha1::new(), 4)), // NOSONAR
                    _ => None,
                };
            }
            if chunk.starts_with(b"NES\x1a") && chunk.len() > INES_HEADER_BYTES {
                let mut hasher = sha1::Sha1::new(); // NOSONAR
                hasher.update(&chunk[INES_HEADER_BYTES..]);
                headerless = Some(hasher);
            }
        } else if let Some(hasher) = headerless.as_mut() {
            hasher.update(chunk);
        }
        if let Some((hasher, width)) = swapped.as_mut() {
            pending.extend_from_slice(chunk);
            let usable = pending.len() - pending.len() % 4;
            let converted: Vec<u8> = pending[..usable]
                .chunks(*width)
                .flat_map(|c| c.iter().rev().copied())
                .collect();
            hasher.update(&converted);
            pending.drain(..usable);
        }
    }
    let mut hashes = vec![hex(&raw.finalize())];
    if let Some((hasher, _)) = swapped {
        hashes.push(hex(&hasher.finalize()));
    }
    if let Some(hasher) = headerless {
        hashes.push(hex(&hasher.finalize()));
    }
    Some(hashes)
}

type RomFileKey = (PathBuf, u64, Option<std::time::SystemTime>);

fn rom_file_key(path: &Path) -> Option<RomFileKey> {
    let meta = fs::metadata(path).ok()?;
    Some((path.to_path_buf(), meta.len(), meta.modified().ok()))
}

type RomFileCache<T> = Mutex<Option<HashMap<RomFileKey, T>>>;

fn cached_rom_file<T: Clone>(
    cache: &RomFileCache<T>,
    path: &Path,
    read: impl FnOnce() -> T,
) -> Option<T> {
    let key = rom_file_key(path)?;
    if let Some(known) = cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|m| m.get(&key).cloned())
    {
        return Some(known);
    }
    let value = read();
    cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(key, value.clone());
    Some(value)
}

fn read_cartridge_id(path: &Path) -> Option<String> {
    let mut header = vec![0u8; 0x40];
    fs::File::open(path).ok()?.read_exact(&mut header).ok()?;
    let header = to_z64(&header)?;
    String::from_utf8(header[0x3c..0x3e].to_vec()).ok()
}

fn is_dolphin_id(id: &str) -> bool {
    id.split(':').next().is_some_and(|id| id.len() == 6)
}

fn read_dolphin_id(path: &Path) -> Option<String> {
    let id = crate::sku::dolphin_game_id(path)?;
    let revision = crate::sku::read_dolphin_disc_header(path)?
        .get(7)
        .copied()?;
    Some(format!("{id}:{revision}"))
}

fn read_game_id(path: &Path, kind: &RomMeta) -> Option<String> {
    static CARTRIDGES: RomFileCache<Option<String>> = Mutex::new(None);
    static DOLPHIN_DISCS: RomFileCache<Option<String>> = Mutex::new(None);
    static PLAYSTATION_DISCS: RomFileCache<Option<String>> = Mutex::new(None);
    let name = path.to_string_lossy();
    if crate::known::extension_to_platform(&name) == Some("n64") {
        return cached_rom_file(&CARTRIDGES, path, || read_cartridge_id(path))?;
    }
    if kind.game_ids.iter().any(|id| is_dolphin_id(id)) {
        return cached_rom_file(&DOLPHIN_DISCS, path, || read_dolphin_id(path))?;
    }
    cached_rom_file(&PLAYSTATION_DISCS, path, || {
        crate::sku::extract_disc_sku(path, "ps2")
    })?
}

fn game_id_matches(wanted: &str, id: &str) -> bool {
    wanted == id || (!wanted.contains(':') && id.split(':').next() == Some(wanted))
}

fn rom_rank(path: &Path, kind: &RomMeta) -> Option<usize> {
    let rank = if kind.game_ids.is_empty() {
        0
    } else {
        let id = read_game_id(path, kind)?;
        kind.game_ids
            .iter()
            .position(|wanted| game_id_matches(wanted, &id))?
    };
    (kind.sha1.is_empty() || matches_rom_hash(path, &kind.sha1)).then_some(rank)
}

fn find_known_rom(root: &Path, kind: &RomMeta) -> Option<PathBuf> {
    let mut best: Option<(usize, PathBuf)> = None;
    for file in list_rom_files(root, &kind.extensions) {
        let Some(rank) = rom_rank(&file, kind) else {
            continue;
        };
        if rank == 0 {
            return Some(file);
        }
        if best.as_ref().is_none_or(|(known, _)| rank < *known) {
            best = Some((rank, file));
        }
    }
    best.map(|(_, file)| file)
}

fn rom_hashes(path: &Path) -> Option<Vec<String>> {
    static HASHES: RomFileCache<Option<Vec<String>>> = Mutex::new(None);
    cached_rom_file(&HASHES, path, || hash_rom_file(path))?
}

fn matches_rom_hash(path: &Path, sha1: &[String]) -> bool {
    fs::metadata(path).is_ok_and(|m| m.len() <= MAX_HASHED_ROM_BYTES)
        && rom_hashes(path).is_some_and(|hashes| hashes.iter().any(|h| sha1.contains(h)))
}

fn list_rom_files(root: &Path, extensions: &[String]) -> Vec<PathBuf> {
    let mut folders = vec![root.to_path_buf()];
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for _ in 0..=ROM_SEARCH_DEPTH {
        if folders.is_empty() || files.len() >= MAX_SEARCHED_ROM_FILES {
            break;
        }
        let mut next = Vec::new();
        for folder in &folders {
            if !fs::canonicalize(folder).is_ok_and(|real| seen.insert(real)) {
                continue;
            }
            let Ok(entries) = fs::read_dir(folder) else {
                continue;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                match fs::metadata(entry.path()) {
                    Ok(t) if t.is_dir() => next.push(entry.path()),
                    Ok(t)
                        if t.is_file()
                            && has_extension(&entry.file_name().to_string_lossy(), extensions) =>
                    {
                        files.push(entry.path())
                    }
                    _ => {}
                }
            }
        }
        folders = next;
    }
    files.truncate(MAX_SEARCHED_ROM_FILES);
    files
}

fn find_game_folder_within(
    directory: &Path,
    meta: &RomMeta,
    depth: usize,
    max: usize,
) -> Option<PathBuf> {
    if is_game_folder(Some(&directory.to_string_lossy()), meta) {
        return Some(directory.to_path_buf());
    }
    if depth >= max {
        return None;
    }
    let mut entries: Vec<_> = fs::read_dir(directory).ok()?.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    entries
        .into_iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .find_map(|e| find_game_folder_within(&e.path(), meta, depth + 1, max))
}

fn search_rom_folders(db: &Db, kind: &RomMeta, downloads: &Path) -> Option<String> {
    if is_folder_rom(kind) {
        if kind.title_ids.is_empty() {
            return None;
        }
        return rom_search_roots(db, kind, downloads)
            .iter()
            .find_map(|root| find_game_folder_within(root, kind, 0, ROM_SEARCH_DEPTH))
            .map(|p| p.to_string_lossy().into_owned());
    }
    if (kind.sha1.is_empty() && kind.game_ids.is_empty()) || kind.extensions.is_empty() {
        return None;
    }
    rom_search_roots(db, kind, downloads)
        .iter()
        .find_map(|root| find_known_rom(root, kind))
        .map(|p| p.to_string_lossy().into_owned())
}

type RomSearchCache = Mutex<Option<HashMap<String, (Instant, Option<String>)>>>;

static ROM_SEARCHES: RomSearchCache = Mutex::new(None);

fn search_rom_folders_cached(
    db: &Db,
    object_id: &str,
    kind: &RomMeta,
    downloads: &Path,
) -> Option<String> {
    let key = format!(
        "{object_id}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}",
        kind.extensions,
        kind.folder,
        kind.title_ids,
        kind.sha1,
        kind.game_ids,
        rom_search_roots(db, kind, downloads)
    );
    if let Some((at, found)) = ROM_SEARCHES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|m| m.get(&key).cloned())
        && at.elapsed()
            < if found.is_some() {
                ROM_SEARCH_CACHE
            } else {
                ROM_SEARCH_RETRY
            }
        && found.as_ref().is_none_or(|p| Path::new(p).exists())
    {
        return found;
    }
    let found = search_rom_folders(db, kind, downloads);
    ROM_SEARCHES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(key, (Instant::now(), found.clone()));
    found
}

enum FromDownload {
    Found(String),
    Waiting,
    None,
}

fn rom_from_download(db: &Db, key: &str, kind: &RomMeta) -> FromDownload {
    let Some(download) = db.get_in::<Value>(keys::DOWNLOADS, key) else {
        return FromDownload::None;
    };
    let status = download
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if matches!(status, "complete" | "seeding") {
        if download.get("extracting").and_then(Value::as_bool) == Some(true) {
            return FromDownload::Waiting;
        }
        return match downloaded_rom_path(&download, kind) {
            Some(found) => FromDownload::Found(found),
            None => FromDownload::None,
        };
    }
    if status != "error" && status != "removed" {
        FromDownload::Waiting
    } else {
        FromDownload::None
    }
}

fn rom_from_discs(db: &Db, key: &str, kind: &RomMeta) -> Option<String> {
    let game: Value = db.get_in(keys::GAMES, key)?;
    if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let discs = game
        .get("discs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let port_discs: HashSet<String> = discs
        .iter()
        .filter(|d| d.get("recompilationSlug").is_some_and(|s| !s.is_null()))
        .filter_map(|d| d.get("path").and_then(Value::as_str).map(str::to_string))
        .collect();
    let mut candidates: Vec<String> = game
        .get("selectedDiscPath")
        .and_then(Value::as_str)
        .map(str::to_string)
        .into_iter()
        .collect();
    candidates.extend(
        discs
            .iter()
            .filter_map(|d| d.get("path").and_then(Value::as_str).map(str::to_string)),
    );
    candidates
        .into_iter()
        .filter(|p| !p.is_empty() && !port_discs.contains(p))
        .find_map(|disc| find_disc_rom(&disc, kind))
}

fn library_rom_path(
    db: &Db,
    object_id: &str,
    kind: &RomMeta,
    downloads: &Path,
    search: bool,
) -> Option<String> {
    if !is_folder_rom(kind) && kind.extensions.is_empty() {
        return None;
    }
    let key = keys::game("launchbox", object_id);
    match rom_from_download(db, &key, kind) {
        FromDownload::Found(found) => return Some(found),
        FromDownload::Waiting => return None,
        FromDownload::None => {}
    }
    if let Some(found) = rom_from_discs(db, &key, kind) {
        return Some(found);
    }
    if !search {
        return None;
    }
    search_rom_folders_cached(db, object_id, kind, downloads)
        .filter(|found| rom_exists(Some(found), kind))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RomState {
    pub handles_rom: bool,
    /// "library" or "file"
    pub source: Option<String>,
    pub rom_path: Option<String>,
    pub library_rom_path: Option<String>,
    pub is_ready: bool,
    pub needs_preparation: bool,
    /// The port takes a game folder (a PS4 dump), picked by its eboot.bin.
    pub is_folder: bool,
    /// without the dot
    pub extensions: Vec<String>,
}

pub(crate) struct Runtime {
    pub(crate) key: &'static str,
    pub(crate) prefix: Option<PathBuf>,
}

impl Runtime {
    pub(crate) fn of(db: &Db, slug: &str) -> Runtime {
        Runtime {
            key: proton::port_platform(slug).key(),
            prefix: proton::port_wine_prefix(db, slug),
        }
    }

    pub(crate) fn resolve(&self, template: &str, base: &Path, rom_name: &str) -> PathBuf {
        resolve_path_in(template, base, rom_name, self.prefix.as_deref())
    }
}

fn copy_target(meta: &RomMeta, base: &Path, rom_name: &str, runtime: &Runtime) -> Option<PathBuf> {
    meta.copy_to
        .get(runtime.key)
        .map(|t| runtime.resolve(t, base, rom_name))
}

fn is_port_ready(
    meta: &RomMeta,
    base: &Path,
    choice: Option<&RomChoice>,
    runtime: &Runtime,
) -> bool {
    let imported = meta
        .imported
        .as_ref()
        .and_then(|i| i.get(runtime.key))
        .cloned()
        .unwrap_or_default();
    if imported
        .iter()
        .any(|t| runtime.resolve(t, base, "").is_file())
    {
        return true;
    }
    copy_target(meta, base, "", runtime).is_some()
        && is_file(choice.and_then(|c| c.prepared_target.as_deref()))
}

pub fn rom_state(db: &Db, r: &Ref, downloads: &Path) -> RomState {
    let meta = rom_meta(&r.slug);
    // an empty ROM kind without the port's metadata
    let kind = meta.clone().unwrap_or_default();
    let dir = install_directory(db, &r.slug, downloads);
    let choice = read_choice(&dir);
    let extensions = kind.extensions.clone();
    let search = choice.as_ref().is_none_or(|c| c.source == "library");
    let library = library_rom_path(db, &r.object_id, &kind, downloads, search);
    let rom_path = match choice.as_ref().map(|c| c.source.as_str()) {
        Some("file") if rom_exists(choice.as_ref().and_then(|c| c.path.as_deref()), &kind) => {
            choice.as_ref().and_then(|c| c.path.clone())
        }
        Some("library") => library.clone(),
        _ => None,
    };
    let is_ready = meta.as_ref().is_some_and(|m| {
        is_port_ready(
            m,
            &base_directory(&dir),
            choice.as_ref(),
            &Runtime::of(db, &r.slug),
        ) || (m.prepare_on_update
            && rom_path.is_some()
            && choice.as_ref().and_then(|c| c.prepared_from.clone()) == rom_path
            && choice.as_ref().and_then(|c| c.prepared_version.clone())
                == read_marker(&dir).map(|m| m.version))
    });
    RomState {
        handles_rom: meta.is_some(),
        source: choice.map(|c| c.source),
        rom_path,
        library_rom_path: library,
        is_ready,
        needs_preparation: meta
            .as_ref()
            .is_some_and(|m| m.path.as_ref().is_some_and(|p| p.installer.is_some())),
        is_folder: is_folder_rom(&kind),
        extensions: extensions
            .iter()
            .map(|e| e.trim_start_matches('.').to_string())
            .collect(),
    }
}

/// Byte-swapped (.v64) and little-endian (.n64) dumps become .z64.
pub fn to_z64(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 4 {
        return None;
    }
    let header = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
    match header {
        0x8037_1240 => Some(data.to_vec()),
        0x3780_4012 => Some(
            data.chunks(2)
                .flat_map(|c| c.iter().rev().copied())
                .collect(),
        ),
        0x4012_3780 => Some(
            data.chunks(4)
                .flat_map(|c| c.iter().rev().copied())
                .collect(),
        ),
        _ => None,
    }
}

/// The dump matches a hash the port publishes (a game folder: one of the game
/// versions it lists).
fn is_supported_rom_version(path: &str, meta: &RomMeta) -> bool {
    if is_folder_rom(meta) {
        return is_supported_game_version(Path::new(path), meta);
    }
    if meta.sha1.is_empty() || is_archive(path) {
        return true;
    }
    let Ok(m) = fs::metadata(path) else {
        return true;
    };
    if m.len() > MAX_HASHED_ROM_BYTES {
        return true;
    }
    rom_hashes(Path::new(path)).is_none_or(|hashes| hashes.iter().any(|h| meta.sha1.contains(h)))
}

/// Why a choice can't be saved (None: it can).
fn check_chosen_rom(source: &str, rom_path: Option<&str>, meta: &RomMeta) -> Option<ActionResult> {
    match source {
        "library" => return None,
        "file" => {}
        _ => return Some(ActionResult::fail("invalid_rom")),
    }
    // a file or a folder
    let Some(rom_path) = rom_path.filter(|p| Path::new(p).exists()) else {
        return Some(ActionResult::fail("rom_not_found"));
    };
    if is_folder_rom(meta) {
        if !has_game_files(Some(rom_path), meta) {
            // An update or patch folder has the eboot.bin but not the whole game.
            let has_eboot = Path::new(rom_path).join("eboot.bin").is_file();
            return Some(ActionResult::fail(if has_eboot {
                "rom_not_full_game"
            } else {
                "rom_wrong_format"
            }));
        }
        return (!is_port_game(Path::new(rom_path), meta))
            .then(|| ActionResult::fail("rom_other_game"));
    }
    let valid = is_file(Some(rom_path)) && has_extension(rom_path, &meta.extensions);
    (!valid).then(|| ActionResult::fail("rom_wrong_format"))
}

/// A folder port's eboot.bin stands for its folder.
fn to_chosen_path(path: Option<&str>, meta: &RomMeta) -> Option<String> {
    path.map(|p| {
        if is_folder_rom(meta) {
            to_game_folder(p)
        } else {
            p.to_string()
        }
    })
}

/// The game folder chosen for a folder port (the library's or a picked one),
/// when it is one.
fn chosen_game_folder(db: &Db, r: &Ref, meta: &RomMeta, downloads: &Path) -> Option<String> {
    let choice = read_choice(&install_directory(db, &r.slug, downloads))?;
    let folder = match choice.source.as_str() {
        "library" => library_rom_path(db, &r.object_id, meta, downloads, true),
        "file" => choice.path,
        _ => None,
    }?;
    is_game_folder(Some(&folder), meta).then_some(folder)
}

/// A PKG error as the install modal's reason.
fn pkg_failure_reason(error: &crate::ps4_pkg::Error) -> &'static str {
    use crate::ps4_pkg::ErrorCode;
    match error.code {
        ErrorCode::NoSpace => "rom_pkg_no_space",
        ErrorCode::Cancelled => "rom_pkg_cancelled",
        ErrorCode::MissingBaseGame => "rom_update_needs_game",
        ErrorCode::OtherGame => "rom_other_game",
        ErrorCode::NotNewer => "rom_pkg_not_newer",
        ErrorCode::KeysUnavailable => "rom_pkg_keys_unavailable",
        _ => "rom_pkg_failed",
    }
}

/// A PS4 game or update PKG of one of the port's games; an update must fit the
/// game folder already chosen.
fn check_chosen_pkg(
    db: &Db,
    r: &Ref,
    pkg: &Path,
    meta: &RomMeta,
    downloads: &Path,
) -> Result<crate::ps4_pkg::Info, ActionResult> {
    use crate::ps4_pkg::Kind;
    if !pkg.exists() {
        return Err(ActionResult::fail("rom_not_found"));
    }
    let info = crate::ps4_pkg::read_info(pkg)
        .ok()
        .filter(|info| !info.is_delta_patch && matches!(info.kind, Kind::Game | Kind::Patch))
        .ok_or_else(|| ActionResult::fail("rom_wrong_format"))?;
    if !meta.title_ids.is_empty() && !meta.title_ids.contains(&info.title_id) {
        return Err(ActionResult::fail("rom_other_game"));
    }
    if info.kind == Kind::Patch {
        let folder = chosen_game_folder(db, r, meta, downloads)
            .ok_or_else(|| ActionResult::fail("rom_update_needs_game"))?;
        crate::ps4_pkg::assert_update_fits(&info, Path::new(&folder))
            .map_err(|error| ActionResult::fail(pkg_failure_reason(&error)))?;
    }
    Ok(info)
}

/// A PS4 game or update PKG picked in the install modal, extracted as the
/// shared PKG job (it shows in Downloads, the modal can close); the game folder
/// it gives is chosen for the port when it ends. Answers once the job is
/// queued.
pub fn extract_rom_pkg(db: &Arc<Db>, r: &Ref, pkg: &str, downloads: &Path) -> ActionResult {
    use crate::ps4_pkg::{self, Kind, actions, job};
    let Some(meta) = rom_meta(&r.slug).filter(is_folder_rom) else {
        return ActionResult::fail("invalid_port");
    };
    let pkg = PathBuf::from(pkg);
    if !ps4_pkg::is_pkg_path(&pkg) {
        return ActionResult::fail("rom_wrong_format");
    }
    if job::is_running() {
        return ActionResult::fail("rom_pkg_busy");
    }
    let info = match check_chosen_pkg(db, r, &pkg, &meta, downloads) {
        Ok(info) => info,
        Err(problem) => return problem,
    };
    if info.kind == Kind::Patch && actions::is_game_running("launchbox", &r.object_id) {
        return ActionResult::fail("rom_game_running");
    }
    let game_directory = chosen_game_folder(db, r, &meta, downloads).map(PathBuf::from);
    // Checked again right before starting: another job may have begun while
    // the PKG was being read.
    if job::is_running() {
        return ActionResult::fail("rom_pkg_busy");
    }
    let mode = if info.kind == Kind::Patch {
        job::Mode::Update
    } else {
        job::Mode::Extract
    };
    let (db, r, downloads) = (db.clone(), r.clone(), downloads.to_path_buf());
    std::thread::Builder::new()
        .name("recompilation-pkg".into())
        .spawn(move || {
            let _ = job::run(
                &db,
                "launchbox",
                &r.object_id,
                mode,
                job::Versions::default(),
                |cancel, on_progress| {
                    let installed = ps4_pkg::install(ps4_pkg::InstallOptions {
                        pkg_path: &pkg,
                        game_directory: game_directory.as_deref(),
                        on_progress,
                        cancel,
                        delete_pkg: false,
                        addon_directory: None,
                    })?;
                    let folder = installed.game_directory.to_string_lossy().into_owned();
                    let saved = set_rom(&db, &r, "file", Some(&folder), &downloads);
                    if !saved.ok {
                        log::warn!(
                            "The extracted game of {} was not chosen: {:?}",
                            r.slug,
                            saved.reason
                        );
                    }
                    Ok(job::format_version(info.app_version.as_deref()))
                },
            );
        })
        .map_or_else(
            |_| ActionResult::fail("rom_pkg_failed"),
            |_| ActionResult::ok(),
        )
}

/// Checks a file picked in the install modal without saving it: a folder port's
/// result carries the game folder, a PKG's says whether it is an update.
pub fn check_rom(db: &Db, r: &Ref, path: &str, downloads: &Path) -> ActionResult {
    let Some(meta) = rom_meta(&r.slug) else {
        return ActionResult::fail("invalid_port");
    };
    if is_folder_rom(&meta) && crate::ps4_pkg::is_pkg_path(Path::new(path)) {
        return match check_chosen_pkg(db, r, Path::new(path), &meta, downloads) {
            Ok(info) => ActionResult {
                is_update: info.kind == crate::ps4_pkg::Kind::Patch,
                ..ActionResult::ok()
            },
            Err(problem) => problem,
        };
    }
    let chosen = to_chosen_path(Some(path), &meta);
    if let Some(problem) = check_chosen_rom("file", chosen.as_deref(), &meta) {
        return problem;
    }
    ActionResult {
        path: chosen.filter(|_| is_folder_rom(&meta)),
        ..ActionResult::ok()
    }
}

/// The game version a port that requires one needs, as players read it
/// (01.21 -> 1.21).
fn required_version_label(meta: &RomMeta) -> String {
    let version = meta
        .app_versions
        .first()
        .map(String::as_str)
        .unwrap_or_default();
    // the leading zeros, as long as a digit follows them
    let zeros = version.len() - version.trim_start_matches('0').len();
    let digit_follows = version[zeros..].starts_with(|c: char| c.is_ascii_digit());
    let drop = if digit_follows {
        zeros
    } else {
        zeros.saturating_sub(1)
    };
    version[drop..].to_string()
}

/// Saves the ROM choice: "library" or a picked "file".
pub fn set_rom(
    db: &Db,
    r: &Ref,
    source: &str,
    path: Option<&str>,
    downloads: &Path,
) -> ActionResult {
    let Some(meta) = rom_meta(&r.slug) else {
        return ActionResult::fail("invalid_port");
    };
    let rom_path = to_chosen_path(path, &meta);
    if let Some(problem) = check_chosen_rom(source, rom_path.as_deref(), &meta) {
        return problem;
    }
    let path = rom_path.as_deref();
    let dir = install_directory(db, &r.slug, downloads);
    let previous = read_choice(&dir);
    let chosen = if source == "file" {
        path.map(str::to_string)
    } else {
        library_rom_path(db, &r.object_id, &meta, downloads, true)
    };
    let checked = chosen
        .as_deref()
        .is_some_and(|p| is_folder_rom(&meta) || !is_archive(p));
    let _ = write_choice(
        &dir,
        &RomChoice {
            prepared_from: previous.as_ref().and_then(|p| p.prepared_from.clone()),
            prepared_target: previous.as_ref().and_then(|p| p.prepared_target.clone()),
            prepared_version: previous.as_ref().and_then(|p| p.prepared_version.clone()),
            launched: false,
            source: source.to_string(),
            path: (source == "file").then(|| path.unwrap_or_default().to_string()),
            checked_from: chosen.clone().filter(|_| checked),
        },
    );
    let supported = !checked
        || chosen
            .as_deref()
            .is_none_or(|p| is_supported_rom_version(p, &meta));
    if supported {
        return ActionResult::ok();
    }
    // The game stays chosen, so its update can be applied over it.
    if meta.require_app_version {
        return ActionResult {
            warning: Some("rom_update_required".into()),
            required_version: Some(required_version_label(&meta)),
            ..ActionResult::ok()
        };
    }
    ActionResult {
        warning: Some("rom_version".into()),
        ..ActionResult::ok()
    }
}

fn should_prepare_after_update(db: &Db, r: &Ref, downloads: &Path) -> bool {
    rom_meta(&r.slug).is_some_and(|m| m.prepare_on_update)
        && rom_state(db, r, downloads).rom_path.is_some()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrepareStep {
    pub step: Option<u32>,
    pub steps: Option<u32>,
    pub title: Option<String>,
    pub percent: Option<u32>,
}

/// An installer output line: "@step 1 3 Title", "@note 40%",
/// "[ 35%] Stage: â€¦".
pub fn read_installer_event(line: &str, current: &PrepareStep) -> Option<PrepareStep> {
    if let Some(rest) = line.strip_prefix("@step ") {
        let mut parts = rest.splitn(3, ' ');
        let step = parts.next()?.parse().ok()?;
        let steps = parts.next()?.parse().ok()?;
        let title = parts.next().filter(|t| !t.is_empty())?.to_string();
        return Some(PrepareStep {
            step: Some(step),
            steps: Some(steps),
            title: Some(title),
            percent: None,
        });
    }
    if let Some(rest) = line.strip_prefix("@note ") {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() && rest[digits.len()..].starts_with('%') {
            return Some(PrepareStep {
                percent: digits.parse().ok(),
                ..current.clone()
            });
        }
        return None;
    }
    let rest = line.strip_prefix('[')?;
    let rest = rest.trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let rest = rest[digits.len()..].strip_prefix("%]")?;
    if digits.is_empty() || !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let colon = rest.find(':')?;
    let title = rest[..colon].trim();
    if title.is_empty() {
        return None;
    }
    Some(PrepareStep {
        percent: digits.parse().ok(),
        title: Some(title.to_string()),
        step: None,
        steps: None,
    })
}

fn unpack_rom(rom: &str, install: &Path, extensions: &[String]) -> Result<String, String> {
    if !is_archive(rom) {
        return Ok(rom.to_string());
    }
    let out = install.join(EXTRACTED_ROM_FOLDER);
    let _ = fs::remove_dir_all(&out);
    hydra_archive::seven_zip::extract(Path::new(rom), &out, &|_| {})?;
    find_rom_in_folder(&out, extensions, 0)
        .map(|(p, _)| p.to_string_lossy().into_owned())
        .ok_or_else(|| "rom_not_found".to_string())
}

fn write_rom_file(source: &str, destination: &Path, format: Option<&str>) -> std::io::Result<()> {
    if format == Some("z64") {
        let data = fs::read(source)?;
        let converted = to_z64(&data).ok_or_else(|| std::io::Error::other("not_n64_rom"))?;
        if converted != data {
            return fs::write(destination, converted);
        }
    }
    if fs::hard_link(source, destination).is_err() {
        fs::copy(source, destination)?;
    }
    Ok(())
}

fn copy_rom(source: &str, target: &Path, format: Option<&str>) -> std::io::Result<()> {
    if Path::new(source) == target {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = PathBuf::from(format!("{}.hydra-partial", target.to_string_lossy()));
    let _ = fs::remove_file(&partial);
    let result = write_rom_file(source, &partial, format).and_then(|_| {
        let _ = fs::remove_file(target);
        fs::rename(&partial, target)
    });
    let _ = fs::remove_file(&partial);
    result
}

fn fill(value: &str, rom: &str) -> String {
    let name = Path::new(rom)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    value.replace("{rom}", rom).replace("{romName}", &name)
}

fn rom_target(
    meta: &RomMeta,
    install: &Path,
    base: &Path,
    rom: &str,
    runtime: &Runtime,
) -> Option<PathBuf> {
    let name = Path::new(rom)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(target) = copy_target(meta, base, &name, runtime) {
        return Some(target);
    }
    if meta.format.as_deref() != Some("z64") || rom.to_lowercase().ends_with(".z64") {
        return None;
    }
    let stem = Path::new(rom)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(
        install
            .join(EXTRACTED_ROM_FOLDER)
            .join(format!("{stem}.z64")),
    )
}

fn run_installer(
    command: &[String],
    install: &Path,
    rom: &str,
    on_step: &mut dyn FnMut(PrepareStep),
) -> Result<(), String> {
    if hydra_core::test_mode::block("recompilation installer") {
        return Err("Big Picture test run: no install".into());
    }
    let (name, args) = command.split_first().ok_or("empty installer")?;
    let executable = if name == "{exe}" {
        read_marker(install)
            .and_then(|m| m.executable_path)
            .map(PathBuf::from)
    } else {
        let candidates = if cfg!(windows) {
            vec![format!("{name}.exe"), name.clone()]
        } else {
            vec![name.clone()]
        };
        candidates
            .into_iter()
            .map(|c| install.join(c))
            .find(|p| p.exists())
    }
    .ok_or_else(|| format!("ROM installer {name} not found"))?;
    let mut cmd = hydra_core::process::command(&executable);
    cmd.args(args.iter().map(|a| fill(a, rom)))
        .current_dir(install)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut current = PrepareStep::default();
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(next) = read_installer_event(line.trim(), &current) {
                current = next.clone();
                on_step(next);
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("ROM installer exited with {:?}", status.code()))
    }
}

/// The ROM path at a key path in a JSON settings file, or as a `key=value` line
/// of a .ini file (its last key).
fn write_rom_config(
    config: &RomConfig,
    base: &Path,
    rom: &str,
    runtime: &Runtime,
) -> std::io::Result<()> {
    let Some(template) = config.file.pick_for(runtime.key) else {
        return Ok(());
    };
    let file = runtime.resolve(template, base, "");
    let is_ini = file
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("ini"));
    if is_ini {
        let Some(key) = config.key.last() else {
            return Ok(());
        };
        return crate::recompilation_port_settings::write_ini_values(
            &file,
            &BTreeMap::from([(key.clone(), rom.to_string())]),
        );
    }
    // decoded lossily; an unreadable file or invalid JSON starts from {}
    let mut root: Value = crate::recompilation_port_settings::read_utf8(&file)
        .and_then(|s| serde_json::from_str(&s).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    let mut node = &mut root;
    for key in &config.key[..config.key.len().saturating_sub(1)] {
        let map = node.as_object_mut().expect("object");
        let entry = map.entry(key.clone()).or_insert_with(|| json!({}));
        if !entry.is_object() {
            *entry = json!({});
        }
        node = entry;
    }
    if let (Some(map), Some(last)) = (node.as_object_mut(), config.key.last()) {
        map.insert(last.clone(), json!(rom));
    }
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        file,
        serde_json::to_string_pretty(&root).unwrap_or_default(),
    )
}

/// The arguments and environment a prepared port starts with.
pub struct Launch {
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
}

/// The marker's name, else the install folder's.
fn port_name(install: &Path) -> String {
    read_marker(install)
        .and_then(|m| m.name)
        .unwrap_or_else(|| {
            install
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

/// Each setting's `key=value` lines, its file seeded from the port's defaults
/// first when it doesn't exist yet.
fn write_port_settings(meta: &RomMeta, base: &Path, runtime: &Runtime) -> std::io::Result<()> {
    for setting in meta.path.iter().flat_map(|p| &p.settings) {
        let Some(template) = setting.file.pick_for(runtime.key) else {
            continue;
        };
        let file = runtime.resolve(template, base, "");
        if let Some(seed) = &setting.seed_from
            && !file.is_file()
        {
            let seed = runtime.resolve(seed, base, "");
            if seed.is_file() {
                if let Some(parent) = file.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&seed, &file)?;
            }
        }
        crate::recompilation_port_settings::write_ini_values(&file, &setting.values)?;
    }
    Ok(())
}

/// The signed-in user's display name.
fn hydra_display_name(db: &Db, api: Option<&HydraApi>) -> Option<String> {
    if !api.is_some_and(HydraApi::is_logged_in) {
        return None;
    }
    db.get::<Value>(keys::USER)?
        .get("displayName")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
}

fn prepare_rom(
    db: &Db,
    api: Option<&HydraApi>,
    r: &Ref,
    install: &Path,
    downloads: &Path,
    on_step: &mut dyn FnMut(PrepareStep),
) -> Result<Launch, String> {
    let Some(meta) = rom_meta(&r.slug) else {
        return Ok(Launch {
            args: Vec::new(),
            env: BTreeMap::new(),
        });
    };
    let state = rom_state(db, r, downloads);
    let choice = read_choice(install);
    let is_new_rom = state.rom_path.is_some()
        && choice.as_ref().and_then(|c| c.prepared_from.clone()) != state.rom_path;
    if state.is_ready && !is_new_rom && !meta.prepare_on_update {
        return Ok(Launch {
            args: Vec::new(),
            env: BTreeMap::new(),
        });
    }
    let (Some(source_rom), Some(choice)) = (state.rom_path.clone(), choice) else {
        return Err("no_rom".into());
    };
    let version = if meta.prepare_on_update {
        read_marker(install).map(|m| m.version)
    } else {
        choice.prepared_version.clone()
    };
    let is_prepared = choice.prepared_from.as_deref() == Some(source_rom.as_str())
        && choice.prepared_version == version;
    // A port that refuses other game versions would only fail once it opens.
    if meta.require_app_version
        && is_folder_rom(&meta)
        && !is_supported_game_version(Path::new(&source_rom), &meta)
    {
        emit(Event::RomUpdateRequired {
            name: port_name(install),
            version: required_version_label(&meta),
        });
        return Err("rom_update_required".into());
    }
    let mut online_env = BTreeMap::new();
    let prepared = (|| -> Result<(String, Option<PathBuf>), String> {
        let mut rom = source_rom.clone();
        if is_folder_rom(&meta) {
            // A game folder is used where it is: nothing to unpack or copy.
        } else if !is_prepared || !is_file(Some(&rom)) {
            rom = unpack_rom(&source_rom, install, &meta.extensions)?;
        } else if is_archive(&source_rom) {
            rom = match find_rom_in_folder(&install.join(EXTRACTED_ROM_FOLDER), &meta.extensions, 0)
            {
                Some((p, _)) => p.to_string_lossy().into_owned(),
                None => unpack_rom(&source_rom, install, &meta.extensions)?,
            };
        }
        let base = base_directory(install);
        let runtime = Runtime::of(db, &r.slug);
        let via_proton = proton::is_proton_port(&r.slug);
        let target = rom_target(&meta, install, &base, &rom, &runtime);
        if let Some(target) = &target
            && (!is_prepared || !target.is_file())
        {
            copy_rom(&rom, target, meta.format.as_deref()).map_err(|e| e.to_string())?;
        }
        let unpacked = rom.clone();
        if let Some(target) = &target {
            rom = target.to_string_lossy().into_owned();
        }
        if let Some(previous) = choice.prepared_target.as_deref()
            && target
                .as_ref()
                .map(|t| t.to_string_lossy().into_owned())
                .as_deref()
                != Some(previous)
            && Path::new(previous) != Path::new(&unpacked)
            && is_inside(Path::new(previous), install)
        {
            let _ = fs::remove_file(previous);
        }
        if let Some(installer) = meta.path.as_ref().and_then(|p| p.installer.clone())
            && (!is_prepared || meta.imported.is_some())
        {
            if via_proton {
                return Err(format!("{}'s ROM setup can't run through Proton", r.slug));
            }
            run_installer(&installer, install, &rom, on_step)?;
        }
        if let Some(config) = meta.path.as_ref().and_then(|p| p.config.as_ref()) {
            let config_rom = if via_proton {
                proton::to_wine_path(&rom)
            } else {
                rom.clone()
            };
            write_rom_config(config, &base, &config_rom, &runtime).map_err(|e| e.to_string())?;
        }
        write_port_settings(&meta, &base, &runtime).map_err(|e| e.to_string())?;
        if let Some(online) = meta.path.as_ref().and_then(|p| p.online.as_ref()) {
            online_env = crate::recompilation_port_settings::online_launch_env(
                online,
                |template| runtime.resolve(template, &base, ""),
                hydra_display_name(db, api).as_deref(),
            );
        }
        // ROMs downloaded or picked inside an archive are only checked once
        // they are unpacked.
        let needs_check = choice.checked_from.as_deref() != Some(source_rom.as_str());
        if needs_check && !is_supported_rom_version(&unpacked, &meta) {
            emit(Event::RomVersionWarning(port_name(install)));
        }
        if !is_prepared
            || needs_check
            || target.as_ref().map(|t| t.to_string_lossy().into_owned()) != choice.prepared_target
        {
            let _ = write_choice(
                install,
                &RomChoice {
                    checked_from: Some(source_rom.clone()),
                    prepared_from: Some(source_rom.clone()),
                    prepared_target: target.as_ref().map(|t| t.to_string_lossy().into_owned()),
                    prepared_version: version.clone(),
                    launched: if is_prepared { choice.launched } else { false },
                    ..choice.clone()
                },
            );
        }
        Ok((rom, target))
    })();
    let (rom, _) = prepared.map_err(|e| {
        log::error!("Failed to prepare the ROM for {}: {e}", r.slug);
        "rom_prepare_failed".to_string()
    })?;
    let pass_rom = meta.imported.is_some() || !(meta.once && is_prepared && choice.launched);
    let rom = if proton::is_proton_port(&r.slug) {
        proton::to_wine_path(&rom)
    } else {
        rom
    };
    let path = meta.path.clone().unwrap_or_default();
    Ok(Launch {
        args: if pass_rom {
            path.arg.iter().map(|a| fill(a, &rom)).collect()
        } else {
            Vec::new()
        },
        env: if pass_rom {
            path.env
                .iter()
                .map(|(k, v)| (k.clone(), fill(v, &rom)))
                .collect::<BTreeMap<_, _>>()
        } else {
            BTreeMap::new()
        }
        .into_iter()
        .chain(online_env)
        .collect(),
    })
}

fn mark_launched(install: &Path) {
    if let Some(choice) = read_choice(install).filter(|c| !c.launched) {
        let _ = write_choice(
            install,
            &RomChoice {
                launched: true,
                ..choice
            },
        );
    }
}

/// The PS4 game folder a folder port uses, or None when it has none.
pub fn game_folder(db: &Db, r: &Ref, downloads: &Path) -> Option<String> {
    rom_meta(&r.slug).filter(is_folder_rom)?;
    rom_state(db, r, downloads)
        .rom_path
        .map(|p| to_game_folder(&p))
}

/// The game folders of the PS4 ports installed for this game. Each port records
/// its game in the install marker, so this works when the game is not in the
/// library.
pub fn list_game_folders(db: &Db, object_id: &str, downloads: &Path) -> Vec<String> {
    meta_slugs()
        .into_iter()
        .filter(|slug| rom_meta(slug).is_some_and(|m| is_folder_rom(&m)))
        .filter(|slug| {
            read_marker(&install_directory(db, slug, downloads))
                .is_some_and(|m| m.object_id == object_id)
        })
        .filter_map(|slug| {
            let r = Ref::parse(object_id, &slug)?;
            game_folder(db, &r, downloads)
        })
        .collect()
}

/// The PS4 ports' game folders for the PKG actions ("Apply PS4 update" on
/// a port's game).
struct PortFolders {
    db: Arc<Db>,
    downloads: Box<dyn Fn() -> PathBuf + Send + Sync>,
}

impl crate::ps4_pkg::actions::PortFolders for PortFolders {
    fn game_folder(&self, object_id: &str, slug: &str) -> Option<PathBuf> {
        let r = Ref::parse(object_id, slug)?;
        game_folder(&self.db, &r, &(self.downloads)()).map(PathBuf::from)
    }

    fn list_game_folders(&self, object_id: &str) -> Vec<PathBuf> {
        list_game_folders(&self.db, object_id, &(self.downloads)())
            .into_iter()
            .map(PathBuf::from)
            .collect()
    }
}

/// Lets the PS4 PKG actions find the ports' game folders (the app at
/// startup); `downloads` is the downloads folder (the default install
/// parent).
pub fn register_port_folders(db: Arc<Db>, downloads: Box<dyn Fn() -> PathBuf + Send + Sync>) {
    crate::ps4_pkg::actions::set_port_folders(Box::new(PortFolders { db, downloads }));
}

/// The TITLE_ID of the game folder chosen for a port (picked or the library's),
/// or None.
pub fn chosen_title_id(db: &Db, r: &Ref, downloads: &Path) -> Option<String> {
    read_title_id(Path::new(&game_folder(db, r, downloads)?))
}

/// Marks the port busy, then prepares its ROM.
fn run_preparation(
    db: &Db,
    api: Option<&HydraApi>,
    r: &Ref,
    install: &Path,
    downloads: &Path,
) -> ActionResult {
    set_insert(&LAUNCHING, &r.slug);
    prepare_progress(&r.slug, "running", &PrepareStep::default());
    let result = prepare_rom(db, api, r, install, downloads, &mut |step| {
        prepare_progress(&r.slug, "running", &step)
    });
    prepare_progress(
        &r.slug,
        if result.is_ok() { "done" } else { "error" },
        &PrepareStep::default(),
    );
    set_remove(&LAUNCHING, &r.slug);
    match result {
        Ok(_) => ActionResult::ok(),
        Err(reason) => ActionResult::fail(&reason),
    }
}

pub fn prepare(db: &Db, api: &HydraApi, r: &Ref, downloads: &Path) -> ActionResult {
    if set_has(&LAUNCHING, &r.slug) {
        return ActionResult::fail("running");
    }
    if set_has(&INSTALLING, &r.slug)
        || set_has(&UNINSTALLING, &r.slug)
        || set_has(&UNLINKING, &r.slug)
    {
        return ActionResult::fail("already_installing");
    }
    let state = install_state(db, r, downloads);
    let Some(path) = state.install_path else {
        return ActionResult::fail("not_installed");
    };
    run_preparation(db, Some(api), r, Path::new(&path), downloads)
}

// ---- launching

/// Hides the port's console window once it shows up.
const HIDE_CONSOLE_SCRIPT: &str = "Add-Type -TypeDefinition 'using System; using System.Text; using System.Runtime.InteropServices; public static class HydraPortConsole { delegate bool EnumProc(IntPtr h, IntPtr l); [DllImport(\"user32.dll\")] static extern bool EnumWindows(EnumProc f, IntPtr l); [DllImport(\"user32.dll\")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); [DllImport(\"user32.dll\")] static extern int GetClassName(IntPtr h, StringBuilder s, int n); [DllImport(\"user32.dll\")] static extern bool IsWindowVisible(IntPtr h); [DllImport(\"user32.dll\")] static extern bool ShowWindow(IntPtr h, int c); public static int Hide(uint pid) { int hidden = 0; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p != pid || !IsWindowVisible(h)) return true; var name = new StringBuilder(64); GetClassName(h, name, 64); if (name.ToString() == \"ConsoleWindowClass\") { ShowWindow(h, 0); hidden++; } return true; }, IntPtr.Zero); return hidden; } }'; $portId = [uint32][Console]::In.ReadLine(); $deadline = (Get-Date).AddSeconds(20); while ((Get-Date) -lt $deadline) { if (-not (Get-Process -Id $portId -ErrorAction SilentlyContinue)) { break }; if ([HydraPortConsole]::Hide($portId) -gt 0) { $deadline = (Get-Date).AddSeconds(2) }; Start-Sleep -Milliseconds 50 }";

fn start_console_hider() -> Option<Child> {
    if !cfg!(windows) {
        return None;
    }
    let mut cmd = hydra_core::process::command("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        HIDE_CONSOLE_SCRIPT,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()
        .map_err(|e| log::warn!("Failed to start the port console hider: {e}"))
        .ok()
}

/// `HYDRA_DEV_STAND_IN_EMULATOR=<executable>` names a port's executable: a
/// test run may start that one stand-in (a fake port), so a scripted window
/// can hold a port session; every other launch stays blocked.
fn is_dev_stand_in(executable: &Path) -> bool {
    std::env::var_os("HYDRA_DEV_STAND_IN_EMULATOR")
        .is_some_and(|path| !path.is_empty() && Path::new(&path) == executable)
}

/// Detached, in the executable's folder, without Hydra's AppImage env.
fn spawn_port(
    executable: &Path,
    launch: &Launch,
    overlay: Option<overlay::Prepared>,
) -> std::io::Result<Child> {
    let stand_in = is_dev_stand_in(executable);
    if !stand_in && hydra_core::test_mode::block("recompilation port launch") {
        return Err(std::io::Error::other("Big Picture test run: no launch"));
    }
    let mut cmd = if stand_in {
        std::process::Command::new(executable)
    } else {
        hydra_core::process::command(executable)
    };
    overlay::configure(&mut cmd, overlay.as_ref(), &launch.env);
    cmd.args(&launch.args)
        .current_dir(executable.parent().unwrap_or(Path::new(".")))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for key in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        cmd.env_remove(key);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let child = cmd.spawn()?;
    if let Some(overlay) = overlay {
        overlay.started(Some(child.id()));
    }
    Ok(child)
}

/// A newly declared entry replaces the recorded executable.
fn refresh_declared_entry(slug: &str, install: &Path, executable: &str) -> String {
    let Some(declared) = declared_entry_for(
        install,
        executable_override(slug).as_deref(),
        proton::port_platform(slug),
    ) else {
        return executable.to_string();
    };
    let declared = declared.to_string_lossy().into_owned();
    if declared == executable {
        return declared;
    }
    if let Some(marker) = read_marker(install) {
        let _ = write_marker(
            install,
            &Marker {
                executable_path: Some(declared.clone()),
                ..marker
            },
        );
    }
    declared
}

fn launch(ctx: &Ctx, r: &Ref) -> ActionResult {
    let state = install_state(ctx.db, r, ctx.downloads);
    let Some(install) = state.install_path.map(PathBuf::from) else {
        return ActionResult::fail(if is_folder_missing(ctx.db, &r.slug) {
            "folder_missing"
        } else {
            "not_installed"
        });
    };
    let Some(executable) = state.executable_path else {
        return ActionResult::fail("no_executable");
    };
    if state.linked && !state.verified {
        return ActionResult::fail("port_update_required");
    }
    let executable = refresh_declared_entry(&r.slug, &install, &executable);
    if !is_inside(Path::new(&executable), &install) {
        return ActionResult::fail("no_executable");
    }
    if !Path::new(&executable).exists() {
        return ActionResult::fail("program_missing");
    }
    if is_running(r) || is_in_use(Some(&executable)) {
        return ActionResult::fail("already_running");
    }
    // the game's files are being written (a PKG extracts or updates)
    if crate::ps4_pkg::job::is_running_for(&r.object_id) {
        return ActionResult::fail("pkg_job_running");
    }
    let mut prepared = false;
    let launch = prepare_rom(
        ctx.db,
        Some(ctx.api),
        r,
        &install,
        ctx.downloads,
        &mut |step| {
            prepared = true;
            prepare_progress(&r.slug, "running", &step);
        },
    );
    if prepared {
        prepare_progress(
            &r.slug,
            if launch.is_ok() { "done" } else { "error" },
            &PrepareStep::default(),
        );
    }
    let mut launch = match launch {
        Ok(launch) => launch,
        Err(reason) => return ActionResult::fail(&reason),
    };
    crate::recompilation_settings::apply_launch(ctx.db, &r.slug, &install, &mut launch);
    if !crate::cloud_save_recompilation::prepare(ctx.api, r, &executable) {
        return ActionResult::fail("cloud_save_conflict");
    }
    let trophies = trophy_context(ctx);
    if let Err(error) = crate::recompilation_trophy_watcher::apply_pending_reset(&trophies, r) {
        log::error!("Failed to apply a saved trophy reset: {error}");
    }
    let key = r.base_key();
    let game: Option<Map<String, Value>> = ctx.db.get_in(keys::GAMES, &key);
    let through_proton = proton::runs_through_proton(Some(&executable));
    let prefix = through_proton
        .then(|| proton::wine_prefix(ctx.db, &r.slug))
        .flatten();
    let overlay = overlay::begin_shared(
        &key,
        &executable,
        game.as_ref(),
        Some(&install),
        &[],
        prefix.as_deref(),
    );
    if through_proton {
        return match proton::launch(
            ctx.db,
            &r.slug,
            Path::new(&executable),
            &launch.args,
            &launch.env,
            overlay,
        ) {
            Ok(launched) => {
                mark_launched(&install);
                start_session(
                    ctx.db,
                    ctx.api,
                    r,
                    PortChild::Proton {
                        pid: launched.pid,
                        exited: launched.exited,
                    },
                    &install,
                    trophies,
                );
                ActionResult::ok()
            }
            Err(e) => {
                log::error!("Failed to launch {} through Proton: {e}", r.slug);
                crate::cloud_save_recompilation::clear_guard(r);
                ActionResult::fail("launch_failed")
            }
        };
    }
    let hider = hides_console(&r.slug).then(start_console_hider).flatten();
    match spawn_port(Path::new(&executable), &launch, overlay) {
        Ok(child) => {
            if let Some(mut hider) = hider
                && let Some(mut stdin) = hider.stdin.take()
            {
                let _ = writeln!(stdin, "{}", child.id());
            }
            mark_launched(&install);
            start_session(
                ctx.db,
                ctx.api,
                r,
                PortChild::Spawned(Arc::new(Mutex::new(child))),
                &install,
                trophies,
            );
            ActionResult::ok()
        }
        Err(e) => {
            if let Some(mut hider) = hider {
                let _ = hider.kill();
            }
            log::error!("Failed to launch recompilation: {e}");
            crate::cloud_save_recompilation::clear_guard(r);
            ActionResult::fail("launch_failed")
        }
    }
}

pub fn play(ctx: &Ctx, r: &Ref) -> ActionResult {
    if set_has(&LAUNCHING, &r.slug) {
        return ActionResult::fail("running");
    }
    if !claim(
        &LAUNCHING,
        &r.slug,
        &[&LAUNCHING, &INSTALLING, &UNINSTALLING, &UNLINKING],
    ) {
        return ActionResult::fail("already_installing");
    }
    let result = launch(ctx, r);
    set_remove(&LAUNCHING, &r.slug);
    result
}

/// Play on the base game's recompilation disc.
pub fn launch_disc(
    ctx: &Ctx,
    object_id: &str,
    slug: &str,
) -> Result<(), crate::launch::LaunchError> {
    use crate::launch::LaunchError;
    let Some(r) = Ref::parse(object_id, slug) else {
        return Err(LaunchError::Failed(format!(
            "RECOMPILATION_LAUNCH_FAILED: {object_id}/{slug}"
        )));
    };
    let rom = rom_state(ctx.db, &r, ctx.downloads);
    if rom.handles_rom && !rom.is_ready && (rom.rom_path.is_none() || rom.needs_preparation) {
        return Err(LaunchError::RecompilationNeedsSetup {
            object_id: r.object_id,
            slug: r.slug,
        });
    }
    let result = play(ctx, &r);
    match result.reason.as_deref() {
        _ if result.ok => Ok(()),
        Some("running" | "cloud_save_conflict") => Ok(()),
        // the game misses the update the port needs: its install modal's
        // update step opens
        Some("rom_update_required") => Err(LaunchError::RecompilationNeedsUpdate {
            object_id: r.object_id,
            slug: r.slug,
        }),
        Some("already_running") => Err(LaunchError::RecompilationAlreadyRunning),
        Some("port_update_required") => Err(LaunchError::RecompilationNeedsPortUpdate {
            object_id: r.object_id,
            slug: r.slug,
        }),
        Some("folder_missing") => Err(LaunchError::RecompilationFolderMissing {
            object_id: r.object_id,
            slug: r.slug,
        }),
        Some("program_missing") => Err(LaunchError::RecompilationProgramMissing {
            object_id: r.object_id,
            slug: r.slug,
        }),
        _ => Err(LaunchError::Failed(format!(
            "RECOMPILATION_LAUNCH_FAILED: {object_id}/{slug}"
        ))),
    }
}

// ---- sessions

#[derive(Clone)]
enum PortChild {
    Spawned(Arc<Mutex<Child>>),
    Proton {
        pid: u32,
        exited: Arc<std::sync::atomic::AtomicBool>,
    },
    External,
}

impl PortChild {
    fn has_exited(&self) -> bool {
        match self {
            PortChild::Spawned(child) => child
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .try_wait()
                .map_or(true, |s| s.is_some()),
            PortChild::Proton { exited, .. } => exited.load(std::sync::atomic::Ordering::SeqCst),
            PortChild::External => true,
        }
    }

    fn pid(&self) -> Option<u32> {
        match self {
            PortChild::Spawned(child) => {
                Some(child.lock().unwrap_or_else(PoisonError::into_inner).id())
            }
            PortChild::Proton { pid, .. } => Some(*pid),
            PortChild::External => None,
        }
    }
}

struct Session {
    r: Ref,
    id: u64,
    child: PortChild,
    started: Instant,
    /// The port's install folder (where [`list_port_process_ids`] looks).
    install: PathBuf,
    trophy_watcher: Option<Arc<crate::recompilation_trophy_watcher::Watcher>>,
}

const PORT_PROCESS_POLL: Duration = Duration::from_secs(2);

/// The handles the port trophy files are found with.
fn trophy_context(ctx: &Ctx) -> crate::recompilation_trophy_watcher::Context {
    crate::recompilation_trophy_watcher::Context {
        db: ctx.db.clone(),
        downloads: ctx.downloads.to_path_buf(),
    }
}

/// A path as compared on this system (no `\\?\` prefix, case-insensitive
/// on Windows).
fn comparable_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if cfg!(windows) {
        PathBuf::from(text.replace('/', "\\").to_lowercase())
    } else {
        PathBuf::from(text)
    }
}

fn is_inside_directory(file: &Path, directory: &Path) -> bool {
    is_inside(&comparable_path(file), &comparable_path(directory))
}

fn process_paths(p: &hydra_launch::processes::ProcessInfo) -> impl Iterator<Item = &str> {
    [
        p.exe.as_deref(),
        p.env("APPIMAGE"),
        p.pe_executable_path.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|path| !path.is_empty())
}

struct PortPrograms {
    folder: Option<PathBuf>,
    files: HashSet<PathBuf>,
}

impl PortPrograms {
    fn of(install: &Path) -> Self {
        let Some(marker) = read_marker(install).filter(Marker::is_linked) else {
            return PortPrograms {
                folder: Some(install.to_path_buf()),
                files: HashSet::new(),
            };
        };
        let mut files = HashSet::new();
        if let Some(executable) = marker.executable_path.as_deref().map(Path::new) {
            files.insert(comparable_path(executable));
            files.extend(fs::canonicalize(executable).map(|path| comparable_path(&path)));
        }
        let real_install = fs::canonicalize(install).ok();
        for base in [Some(install), real_install.as_deref()]
            .into_iter()
            .flatten()
        {
            files.extend(
                marker
                    .installed_files
                    .iter()
                    .map(|file| comparable_path(&base.join(file))),
            );
        }
        PortPrograms {
            folder: None,
            files,
        }
    }

    fn has(&self, path: &str) -> bool {
        let path = Path::new(path);
        self.folder
            .as_deref()
            .is_some_and(|folder| is_inside_directory(path, folder))
            || self.files.contains(&comparable_path(path))
    }

    fn runs(&self, p: &hydra_launch::processes::ProcessInfo) -> bool {
        process_paths(p).any(|path| self.has(path))
    }
}

fn list_port_process_ids(install: &Path) -> Vec<u32> {
    let programs = PortPrograms::of(install);
    hydra_launch::processes::list()
        .into_iter()
        .filter(|p| programs.runs(p))
        .map(|p| p.pid)
        .collect()
}

pub fn port_executables(install: &Path) -> Vec<String> {
    let programs = PortPrograms::of(install);
    let mut found: Vec<String> = Vec::new();
    for p in hydra_launch::processes::list() {
        for path in process_paths(&p) {
            if programs.has(path) && !found.iter().any(|f| f == path) {
                found.push(path.to_string());
            }
        }
    }
    found
}

pub struct RunningPort {
    pub base_key: String,
    pub slug: String,
    pub process_id: Option<u32>,
    pub install: PathBuf,
}

pub fn running_ports() -> Vec<RunningPort> {
    SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|s| RunningPort {
            base_key: s.r.base_key(),
            slug: s.r.slug.clone(),
            process_id: s.child.pid(),
            install: s.install.clone(),
        })
        .collect()
}

/// After the launcher exited, the game left running has no parent to kill.
fn close_port_processes(install: &Path) {
    for pid in list_port_process_ids(install) {
        if cfg!(windows) {
            crate::process_tree::kill_windows_process_tree(pid, "recompilation");
        } else {
            let _ = hydra_core::process::command("kill")
                .args(["-TERM", &pid.to_string()])
                .status();
        }
    }
}

static SESSIONS: Mutex<Vec<Session>> = Mutex::new(Vec::new());
static NEXT_SESSION: Mutex<u64> = Mutex::new(0);

pub fn is_running(r: &Ref) -> bool {
    SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|s| s.r == *r)
}

/// Every port of this game running now; several can run at once.
pub fn list_running_slugs(object_id: &str) -> Vec<String> {
    SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|s| s.r.object_id == object_id)
        .map(|s| s.r.slug.clone())
        .collect()
}

/// After a reset, the running ports of the game stop counting their old
/// trophies. Blocking.
pub fn forget_running_trophies(object_id: &str) {
    let watchers: Vec<_> = SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|s| s.r.object_id == object_id)
        .filter_map(|s| s.trophy_watcher.clone())
        .collect();
    for watcher in watchers {
        watcher.forget();
    }
}

pub fn find_running(object_id: &str) -> Option<Ref> {
    SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|s| s.r.object_id == object_id)
        .map(|s| s.r.clone())
}

/// Kill the port: its whole process tree on Windows (a PS4 port runs the game
/// in a child process), SIGTERM to its group and SIGKILL after 10s elsewhere. A
/// launcher that already exited leaves the processes running from the port's
/// folder, which are closed instead.
pub fn close(r: &Ref) -> bool {
    let Some((child, install)) = SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|s| s.r == *r)
        .map(|s| (s.child.clone(), s.install.clone()))
    else {
        return false;
    };
    let child = match child {
        PortChild::Spawned(child) => child,
        PortChild::Proton { pid, exited } => {
            if !exited.load(std::sync::atomic::Ordering::SeqCst) {
                signal_group(pid);
            }
            std::thread::spawn(move || close_port_processes(&install));
            return true;
        }
        PortChild::External => {
            std::thread::spawn(move || close_port_processes(&install));
            return true;
        }
    };
    let exited = child
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .try_wait()
        .is_ok_and(|s| s.is_some());
    if exited {
        std::thread::spawn(move || close_port_processes(&install));
        return true;
    }
    #[cfg(windows)]
    {
        let pid = child.lock().unwrap_or_else(PoisonError::into_inner).id();
        crate::process_tree::kill_windows_process_tree(pid, "recompilation");
        true
    }
    #[cfg(not(windows))]
    close_unix(&child)
}

#[cfg(unix)]
fn signal_group(pid: u32) {
    let _ = hydra_core::process::command("kill")
        .args(["-TERM", &format!("-{pid}")])
        .status();
}

#[cfg(not(unix))]
fn signal_group(_pid: u32) {}

/// Unix: SIGTERM to the port's group, SIGKILL after 10s; else a kill.
#[cfg(not(windows))]
fn close_unix(child: &Arc<Mutex<Child>>) -> bool {
    #[cfg(unix)]
    {
        let pid = child.lock().unwrap_or_else(PoisonError::into_inner).id();
        let group = format!("-{pid}");
        if hydra_core::process::command("kill")
            .args(["-TERM", &group])
            .status()
            .is_ok_and(|s| s.success())
        {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(10));
                let _ = hydra_core::process::command("kill")
                    .args(["-KILL", &group])
                    .status();
            });
            return true;
        }
    }
    let killed = child
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .kill()
        .is_ok();
    killed
}

type EndedSession = (
    Ref,
    f64,
    Option<Arc<crate::recompilation_trophy_watcher::Watcher>>,
);

/// The session, its time and its trophy watcher.
fn end_session(id: u64) -> Option<EndedSession> {
    let mut sessions = SESSIONS.lock().unwrap_or_else(PoisonError::into_inner);
    let index = sessions.iter().position(|s| s.id == id)?;
    let session = sessions.remove(index);
    watcher::clear_external_running(&session.r.port_key());
    Some((
        session.r,
        session.started.elapsed().as_millis() as f64,
        session.trophy_watcher,
    ))
}

fn current_session(id: u64) -> bool {
    SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|s| s.id == id)
}

/// The base game in the library (and on the profile).
fn base_game(db: &Db, api: &HydraApi, r: &Ref) -> Option<Map<String, Value>> {
    let key = r.base_key();
    let existing: Option<Map<String, Value>> = db.get_in(keys::GAMES, &key);
    if let Some(game) = existing
        .clone()
        .filter(|g| g.get("isDeleted").and_then(Value::as_bool) != Some(true))
    {
        if game.get("remoteId").is_none_or(Value::is_null)
            && api.is_logged_in()
            && !crate::dry_run()
        {
            let _ = library_actions::create_game(db, api, &game);
        }
        return Some(game);
    }
    let details = api
        .get(&r.api_path(), &[], Options::public())
        .ok()
        .and_then(|d| d.get("game").cloned());
    let text = |k: &str| {
        details
            .as_ref()
            .and_then(|d| d.get(k))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let game: Map<String, Value> = match existing {
        Some(mut game) => {
            game.insert("isDeleted".into(), json!(false));
            game.insert("addedToLibraryAt".into(), json!(library_actions::now_iso()));
            if game.get("platform").is_none_or(Value::is_null) {
                game.insert("platform".into(), text("platform"));
            }
            game
        }
        None => serde_json::from_value(json!({
            "title": details.as_ref().and_then(|d| d.get("title")).cloned().unwrap_or(json!(r.slug)),
            "iconUrl": text("iconUrl"),
            "libraryHeroImageUrl": text("libraryHeroImageUrl"),
            "logoImageUrl": text("logoImageUrl"),
            "objectId": r.object_id,
            "shop": "launchbox",
            "remoteId": null,
            "isDeleted": false,
            "playTimeInMilliseconds": 0,
            "lastTimePlayed": null,
            "addedToLibraryAt": library_actions::now_iso(),
            "platform": text("platform"),
            "source": "hydra",
        }))
        .unwrap_or_default(),
    };
    let _ = db.put_in(keys::GAMES, &key, &game);
    emit(Event::Library);
    if api.is_logged_in() && !crate::dry_run() {
        let _ = library_actions::create_game(db, api, &game);
    }
    Some(game)
}

/// The session's time goes to the base game.
fn credit_playtime(db: &Db, api: &HydraApi, key: &str, delta: f64) {
    let Some(game) = db.get_in::<Map<String, Value>>(keys::GAMES, key) else {
        return;
    };
    let pending = delta
        + game
            .get("unsyncedDeltaPlayTimeInMilliseconds")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
    let last = library_actions::now_iso();
    watcher::persist(db, key, |g| {
        let current = g
            .get("playTimeInMilliseconds")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        g.insert("playTimeInMilliseconds".into(), json!(current + delta));
        g.insert("lastTimePlayed".into(), json!(last));
    });
    emit(Event::Library);
    if crate::dry_run() {
        eprintln!("[dry-run] recompilation playtime for {key}: +{pending:.0}ms");
        watcher::persist(db, key, |g| {
            g.insert("unsyncedDeltaPlayTimeInMilliseconds".into(), json!(pending));
        });
        return;
    }
    if game.get("remoteId").is_none_or(Value::is_null) {
        let mut payload = game.clone();
        payload.insert("lastTimePlayed".into(), json!(last));
        let _ = library_actions::create_game(db, api, &payload);
        return;
    }
    let ok = watcher::track_playtime(db, api, &game, pending, &last).is_ok();
    if ok {
        watcher::notify_synced(watcher::Synced::Session);
    }
    watcher::persist(db, key, |g| {
        g.insert(
            "unsyncedDeltaPlayTimeInMilliseconds".into(),
            json!(if ok { 0.0 } else { pending }),
        );
    });
    if ok {
        emit(Event::Library);
    }
}

fn start_session(
    db: &Arc<Db>,
    api: &Arc<HydraApi>,
    r: &Ref,
    child: PortChild,
    install: &Path,
    trophies: crate::recompilation_trophy_watcher::Context,
) {
    let id = {
        let mut next = NEXT_SESSION.lock().unwrap_or_else(PoisonError::into_inner);
        *next += 1;
        *next
    };
    // Started before the wait for the library, so a port that exits right
    // away still has its trophies read when the session finishes.
    let trophy_watcher =
        crate::recompilation_trophy_watcher::start(trophies, api.clone(), r, &r.base_key());
    SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Session {
            r: r.clone(),
            id,
            child: child.clone(),
            started: Instant::now(),
            install: install.to_path_buf(),
            trophy_watcher,
        });
    watcher::set_external_running(&r.port_key(), &r.base_key(), Some(&r.slug));
    emit(Event::Session);
    let (db, api, r, install) = (db.clone(), api.clone(), r.clone(), install.to_path_buf());
    std::thread::Builder::new()
        .name("recompilation-session".into())
        .spawn(move || {
            base_game(&db, &api, &r);
            let mut next_ping = Instant::now();
            // Some launchers start the game and exit (bbport with --play), so
            // the session ends only once nothing runs from the port's folder.
            let mut launcher_exited = false;
            let mut next_process_check = Instant::now();
            loop {
                if !current_session(id) {
                    break;
                }
                if !launcher_exited {
                    launcher_exited = child.has_exited();
                    if launcher_exited {
                        if list_port_process_ids(&install).is_empty() {
                            break;
                        }
                        next_process_check = Instant::now() + PORT_PROCESS_POLL;
                    }
                } else if Instant::now() >= next_process_check {
                    if list_port_process_ids(&install).is_empty() {
                        break;
                    }
                    next_process_check = Instant::now() + PORT_PROCESS_POLL;
                }
                if Instant::now() >= next_ping {
                    next_ping = Instant::now() + PRESENCE_HEARTBEAT;
                    if let Some(game) = db.get_in::<Map<String, Value>>(keys::GAMES, &r.base_key())
                        && game.get("remoteId").is_some_and(|v| !v.is_null())
                        && api.is_logged_in()
                    {
                        if crate::dry_run() {
                            eprintln!("[dry-run] recompilation presence ping");
                        } else {
                            let _ = watcher::track_playtime(
                                &db,
                                &api,
                                &game,
                                0.0,
                                &library_actions::now_iso(),
                            );
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            if let Some((r, delta, trophy_watcher)) = end_session(id) {
                emit(Event::Session);
                log::info!(
                    "[Recompilation] {}/{} closed (+{:.0}s)",
                    r.object_id,
                    r.slug,
                    delta / 1000.0
                );
                // The trophy files are cleaned before the cloud backup reads
                // them (SpartanPort backs up trophies.dat), then the post-exit
                // backup runs beside the playtime
                if let Some(trophy_watcher) = trophy_watcher {
                    trophy_watcher.finish(true);
                }
                let backup = crate::cloud_save_recompilation::post_exit(&r);
                credit_playtime(&db, &api, &r.base_key(), delta);
                if let Some(backup) = backup {
                    let _ = backup.join();
                }
            }
        })
        .expect("recompilation session thread");
}

/// Running ports' time is saved as unsynced.
pub fn save_playtime_on_quit(db: &Db) {
    let ids: Vec<u64> = SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|s| s.id)
        .collect();
    for id in ids {
        let Some((r, delta, trophy_watcher)) = end_session(id) else {
            continue;
        };
        // The port keeps running after Hydra quits: the last trophy read
        // runs now, and a clean-up after a reset waits for the next launch.
        if let Some(trophy_watcher) = trophy_watcher {
            trophy_watcher.finish(false);
        }
        let key = r.base_key();
        let last = library_actions::now_iso();
        watcher::persist(db, &key, |g| {
            let current = g
                .get("playTimeInMilliseconds")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let pending = g
                .get("unsyncedDeltaPlayTimeInMilliseconds")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            g.insert("playTimeInMilliseconds".into(), json!(current + delta));
            g.insert("lastTimePlayed".into(), json!(last));
            g.insert(
                "unsyncedDeltaPlayTimeInMilliseconds".into(),
                json!(pending + delta),
            );
        });
    }
}

fn path_hash(path: &Path) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

struct KnownPort {
    modified: SystemTime,
    size: u64,
    slug: String,
    object_id: String,
    executable: Option<String>,
    linked: bool,
    real_paths: [Option<PathBuf>; 2],
    files: HashSet<u64>,
}

impl KnownPort {
    fn read(install: &Path) -> Option<Self> {
        let file = fs::metadata(install.join(INSTALL_MARKER_FILE)).ok()?;
        let marker = read_marker(install)?;
        let linked = marker.is_linked();
        let real_paths = real_paths(install, marker.executable_path.as_deref());
        let files = if linked {
            PortPrograms::of(install).files
        } else {
            HashSet::new()
        };
        Some(KnownPort {
            modified: file.modified().ok()?,
            size: file.len(),
            slug: marker.slug,
            object_id: marker.object_id,
            executable: marker.executable_path,
            linked,
            real_paths,
            files: files.iter().map(|path| path_hash(path)).collect(),
        })
    }

    fn is_current(&self, install: &Path) -> bool {
        fs::metadata(install.join(INSTALL_MARKER_FILE)).is_ok_and(|file| {
            file.len() == self.size && file.modified().is_ok_and(|time| time == self.modified)
        }) && (!self.linked || self.real_paths == real_paths(install, self.executable.as_deref()))
    }

    fn may_run(&self, install: &Path, running: &[PathBuf]) -> bool {
        if self.linked {
            running
                .iter()
                .any(|path| self.files.contains(&path_hash(path)))
        } else {
            let folder = comparable_path(install);
            running.iter().any(|path| is_inside(path, &folder))
        }
    }
}

fn real_paths(install: &Path, executable: Option<&str>) -> [Option<PathBuf>; 2] {
    [
        fs::canonicalize(install).ok(),
        executable.and_then(|path| fs::canonicalize(path).ok()),
    ]
}

type Processes = Arc<[hydra_launch::processes::ProcessInfo]>;

struct KnownPorts {
    installs: SublevelCache<PathBuf>,
    ports: HashMap<PathBuf, KnownPort>,
    idle: Option<(Processes, Vec<(Ref, PathBuf)>)>,
}

impl KnownPorts {
    fn new() -> Self {
        KnownPorts {
            installs: SublevelCache::new(keys::RECOMPILATION_INSTALLS),
            ports: HashMap::new(),
            idle: None,
        }
    }

    fn has_installs(&mut self, db: &Db) -> bool {
        let refreshed = self
            .installs
            .refresh(db, |_, dir: String| Some(PathBuf::from(dir)));
        refreshed.is_ok() && !self.installs.entries().is_empty()
    }

    fn installed(&mut self, db: &Db) -> Vec<(Ref, PathBuf)> {
        if !self.has_installs(db) {
            self.ports.clear();
            return Vec::new();
        }
        let installs = self.installs.entries().clone();
        let mut known = std::mem::take(&mut self.ports);
        let mut ports = Vec::new();
        for (slug, dir) in installs {
            let port = match known.remove(&dir).filter(|port| port.is_current(&dir)) {
                Some(port) => {
                    if !port.slug.is_empty() {
                        proton::remember_port_runtime(&port.slug, port.executable.as_deref());
                    }
                    port
                }
                None => match KnownPort::read(&dir) {
                    Some(port) => {
                        self.idle = None;
                        port
                    }
                    None => continue,
                },
            };
            if port.slug == slug {
                ports.push((
                    Ref {
                        object_id: port.object_id.clone(),
                        slug,
                    },
                    dir.clone(),
                ));
            }
            self.ports.insert(dir, port);
        }
        ports
    }

    fn may_run(&self, install: &Path, running: &[PathBuf]) -> bool {
        self.ports
            .get(install)
            .is_none_or(|port| port.may_run(install, running))
    }

    fn were_idle(&self, processes: &Processes, ports: &[(Ref, PathBuf)]) -> bool {
        self.idle
            .as_ref()
            .is_some_and(|(list, idle)| Arc::ptr_eq(list, processes) && idle == ports)
    }
}

fn detect_external_launches(
    db: &Arc<Db>,
    api: &Arc<HydraApi>,
    downloads: &Path,
    known: &mut KnownPorts,
    processes: Processes,
) {
    let ports: Vec<(Ref, PathBuf)> = known
        .installed(db)
        .into_iter()
        .filter(|(r, _)| !is_running(r))
        .collect();
    if ports.is_empty() {
        return;
    }
    if known.were_idle(&processes, &ports) {
        return;
    }
    let running: Vec<PathBuf> = processes
        .iter()
        .flat_map(process_paths)
        .map(|path| comparable_path(Path::new(path)))
        .collect();
    known.idle = None;
    if !ports
        .iter()
        .any(|(_, install)| known.may_run(install, &running))
    {
        known.idle = Some((processes, ports));
        return;
    }
    for (r, install) in ports {
        if is_running(&r) || is_busy(&r.slug) || !known.may_run(&install, &running) {
            continue;
        }
        let programs = PortPrograms::of(&install);
        if !processes.iter().any(|p| programs.runs(p)) {
            continue;
        }
        log::info!(
            "[Recompilation] {}/{} opened outside Hydra",
            r.object_id,
            r.slug
        );
        let trophies = crate::recompilation_trophy_watcher::Context {
            db: db.clone(),
            downloads: downloads.to_path_buf(),
        };
        start_session(db, api, &r, PortChild::External, &install, trophies);
    }
}

pub fn start_external_launch_watch(
    db: Arc<Db>,
    api: Arc<HydraApi>,
    downloads: Box<dyn Fn() -> PathBuf + Send + Sync>,
) {
    std::thread::Builder::new()
        .name("recompilation-external-launch".into())
        .spawn(move || {
            let mut known = KnownPorts::new();
            loop {
                std::thread::sleep(EXTERNAL_LAUNCH_POLL - NEXT_PROCESSES_WAIT);
                let processes = if known.has_installs(&db) {
                    hydra_launch::processes::next_shared_list(NEXT_PROCESSES_WAIT)
                } else {
                    std::thread::sleep(NEXT_PROCESSES_WAIT);
                    if !known.has_installs(&db) {
                        continue;
                    }
                    hydra_launch::processes::shared_list()
                };
                detect_external_launches(&db, &api, &downloads(), &mut known, processes);
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default();
            let path = std::env::temp_dir().join(format!(
                "hydra-recomp-test-{name}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    #[test]
    fn installed_files_skip_absolute_and_parent_entries() {
        let dir = TempDir::new("resolve");
        write(&dir.0.join("data/game.bin"));
        let outside = std::env::temp_dir().join("outside.bin");
        let files = vec![
            "data/game.bin".to_string(),
            "../outside.bin".to_string(),
            outside.to_string_lossy().into_owned(),
            "data/../data/game.bin".to_string(),
        ];
        let resolved = resolve_installed_files(&dir.0, &files);
        assert_eq!(resolved, vec![dir.0.join("data/game.bin")]);
    }

    #[cfg(unix)]
    #[test]
    fn installed_files_skip_symlinked_folders() {
        let dir = TempDir::new("symlink");
        let shared = TempDir::new("shared");
        write(&shared.0.join("default.cfg"));
        std::os::unix::fs::symlink(&shared.0, dir.0.join("data")).unwrap();
        let resolved = resolve_installed_files(&dir.0, &["data/default.cfg".to_string()]);
        assert!(resolved.is_empty());
        assert!(shared.0.join("default.cfg").exists());
    }

    fn write_disc(path: &Path, content: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut data = vec![0u8; 0x100];
        data[..content.len()].copy_from_slice(content);
        fs::write(path, data).unwrap();
    }

    #[test]
    fn every_rom_port_can_be_searched() {
        for slug in meta_slugs() {
            let Some(meta) = rom_meta(&slug) else {
                continue;
            };
            assert!(
                !meta.sha1.is_empty() || !meta.game_ids.is_empty() || !meta.title_ids.is_empty(),
                "{slug}"
            );
        }
    }

    #[test]
    fn finds_ps2_disc_by_serial_past_many_files_and_in_subfolders() {
        let root = TempDir::new("ps2-search");
        let boot = b"BOOT2 = cdrom0:\\SLUS_216.78;1";
        for index in 0..60 {
            write_disc(
                &root.0.join(format!("A{index}.iso")),
                b"BOOT2 = cdrom0:\\SLUS_200.02;1",
            );
        }
        let meta = rom_meta("tenkaichi3decomp").unwrap();
        assert_eq!(find_known_rom(&root.0, &meta), None);
        let nested = root.0.join("Dragon Ball").join("USA").join("game.iso");
        write_disc(&nested, boot);
        assert_eq!(find_known_rom(&root.0, &meta), Some(nested));
    }

    #[test]
    fn dolphin_discs_match_their_revision_and_order() {
        let root = TempDir::new("dolphin-search");
        write_disc(&root.0.join("a.iso"), b"GALE01\0\0");
        let melee = rom_meta("melee-pc").unwrap();
        assert_eq!(find_known_rom(&root.0, &melee), None);
        let supported = root.0.join("b.iso");
        write_disc(&supported, b"GALE01\0\x02");
        assert_eq!(find_known_rom(&root.0, &melee), Some(supported));

        write_disc(&root.0.join("c.iso"), b"GZ2P01\0\0");
        let usa = root.0.join("d.iso");
        write_disc(&usa, b"GZ2E01\0\0");
        let dusklight = rom_meta("dusklight").unwrap();
        assert_eq!(find_known_rom(&root.0, &dusklight), Some(usa));
    }

    #[test]
    fn empty_folders_go_and_others_stay() {
        let dir = TempDir::new("folders");
        let deleted = dir.0.join("a/b/old.bin");
        write(&deleted);
        write(&dir.0.join("c/keep.cfg"));
        let kept_folder_file = dir.0.join("c/new.bin");
        write(&kept_folder_file);
        fs::remove_file(&deleted).unwrap();
        fs::remove_file(&kept_folder_file).unwrap();
        remove_empty_folders(&dir.0, &[deleted, kept_folder_file]);
        assert!(!dir.0.join("a").exists());
        assert!(dir.0.join("c/keep.cfg").exists());
        assert!(dir.0.exists());
    }

    #[test]
    fn failed_deletes_stay_recorded() {
        let dir = Path::new("/port");
        let installed = vec![
            "a.bin".to_string(),
            "b/c.bin".to_string(),
            "d.bin".to_string(),
        ];
        let failed = vec![dir.join("b/c.bin")];
        assert_eq!(
            remaining_installed_files(&installed, dir, &failed),
            vec!["b/c.bin".to_string()]
        );
    }

    #[test]
    fn linked_ports_match_only_their_own_programs() {
        let dir = TempDir::new("process-folder");
        let executable = dir.0.join("Zelda/zelda.exe");
        write(&executable);
        let marker = |linked| Marker {
            slug: "zelda".into(),
            executable_path: Some(executable.to_string_lossy().into_owned()),
            asset_name: "zelda.zip".into(),
            linked,
            installed_files: vec!["Zelda/game.exe".into()],
            ..Marker::default()
        };
        let runs = |file: &str| PortPrograms::of(&dir.0).has(&dir.0.join(file).to_string_lossy());
        write_marker(&dir.0, &marker(true)).unwrap();
        assert!(runs("Zelda/zelda.exe"));
        assert!(runs("Zelda/game.exe"));
        assert!(!runs("Zelda/other.exe"));
        write_marker(&dir.0, &marker(false)).unwrap();
        assert!(runs("Zelda/other.exe"));
    }

    #[test]
    fn a_known_port_follows_its_marker() {
        let dir = TempDir::new("known-port");
        let executable = dir.0.join("Zelda/zelda.exe");
        write(&executable);
        let marker = |linked, file: &str| Marker {
            slug: "zelda".into(),
            executable_path: Some(executable.to_string_lossy().into_owned()),
            asset_name: "zelda.zip".into(),
            linked,
            installed_files: vec![file.into()],
            ..Marker::default()
        };
        let runs = |port: &KnownPort, file: &str| {
            port.may_run(&dir.0, &[comparable_path(&dir.0.join(file))])
        };
        assert!(KnownPort::read(&dir.0).is_none());

        write_marker(&dir.0, &marker(true, "Zelda/game.exe")).unwrap();
        let port = KnownPort::read(&dir.0).unwrap();
        assert!(port.is_current(&dir.0));
        assert!(runs(&port, "Zelda/zelda.exe"));
        assert!(runs(&port, "ZELDA/Game.exe") || !cfg!(windows));
        assert!(!runs(&port, "Zelda/other.exe"));

        write_marker(&dir.0, &marker(true, "Zelda/renamed.exe")).unwrap();
        assert!(!port.is_current(&dir.0));
        write_marker(&dir.0, &marker(false, "Zelda/game.exe")).unwrap();
        assert!(!port.is_current(&dir.0));
        assert!(runs(&KnownPort::read(&dir.0).unwrap(), "Zelda/other.exe"));

        fs::remove_file(dir.0.join(INSTALL_MARKER_FILE)).unwrap();
        assert!(!port.is_current(&dir.0));
    }

    #[test]
    fn removing_an_install_deletes_the_marker_last() {
        let dir = TempDir::new("remove-install");
        write(&dir.0.join("bin/zelda.exe"));
        write(&dir.0.join("data.bin"));
        write_marker(&dir.0, &Marker::default()).unwrap();
        let marker = dir.0.join(INSTALL_MARKER_FILE);
        let kept_until_the_end = std::cell::Cell::new(true);
        remove_install_folder(&dir.0, &|_, _| {
            kept_until_the_end.set(kept_until_the_end.get() && marker.exists());
        })
        .unwrap();
        assert!(kept_until_the_end.get());
        assert!(!dir.0.exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_file_keeps_the_marker() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TempDir::new("locked-install");
        write(&dir.0.join("bin/zelda.exe"));
        write_marker(&dir.0, &Marker::default()).unwrap();
        let locked = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dir.0.join("bin/zelda.exe"))
            .unwrap();
        assert!(remove_install_folder(&dir.0, &|_, _| {}).is_err());
        assert!(dir.0.join(INSTALL_MARKER_FILE).exists());
        drop(locked);
        remove_install_folder(&dir.0, &|_, _| {}).unwrap();
        assert!(!dir.0.exists());
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn user_files_are_found_in_any_letter_case() {
        let user_files: HashSet<String> = [file_key("assets/foo.bin")].into_iter().collect();
        let merged = merge_installed_files(
            None,
            vec!["Assets/Foo.bin".to_string(), "new.bin".to_string()],
            &user_files,
        );
        assert_eq!(merged, vec!["new.bin".to_string()]);
    }

    #[test]
    fn relinked_install_keeps_only_the_recorded_files() {
        let r = Ref {
            object_id: "1".to_string(),
            slug: "zelda".to_string(),
        };
        let installed = |files: &[&str]| Marker {
            slug: "zelda".to_string(),
            asset_name: "zelda.zip".to_string(),
            installed_files: files.iter().map(|f| f.to_string()).collect(),
            ..Marker::default()
        };
        let moved = Path::new("moved").join("zelda.exe");

        let recorded = relinked_marker(installed(&["zelda.exe"]), &r, &moved);
        assert!(recorded.is_linked());
        assert_eq!(recorded.installed_files, vec!["zelda.exe".to_string()]);

        let unrecorded = relinked_marker(installed(&[]), &r, &moved);
        assert!(unrecorded.is_linked());
        assert!(unrecorded.installed_files.is_empty());
    }

    #[test]
    fn user_files_are_never_added_to_installed_files() {
        let previous = Marker {
            installed_files: vec!["old.bin".to_string()],
            ..Marker::default()
        };
        let user_files: HashSet<String> = ["config.ini".to_string()].into_iter().collect();
        let merged = merge_installed_files(
            Some(&previous),
            vec![
                "old.bin".to_string(),
                "config.ini".to_string(),
                "new.bin".to_string(),
            ],
            &user_files,
        );
        assert_eq!(merged, vec!["old.bin".to_string(), "new.bin".to_string()]);
    }
}

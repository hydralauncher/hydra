use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::recompilation::{PortPath, base_directory, resolve_path};
use crate::recompilation_settings::write_atomically;

const STORE_FILE: &str = ".hydra-recompilation-mods.json";
const DISABLED: &str = ".disabled";
const MANIFEST_MAX_BYTES: u64 = 1024 * 1024;
const DOWNLOAD_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const EXTRACT_MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const EXTRACT_MAX_ENTRIES: usize = 20_000;
const CATALOG_TTL: Duration = Duration::from_secs(600);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 30);
const GAMEBANANA_PAGES: usize = 20;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    N64,
    Suffix,
    OrderJson,
    Flags,
    ActiveList,
    OptionFlags,
    Manual,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum SourceSpec {
    Thunderstore {
        community: String,
    },
    Gamebanana {
        game: u64,
    },
    Dk64 {
        url: String,
    },
    Gen1 {
        url: String,
        #[serde(default)]
        games: Vec<String>,
        #[serde(default)]
        untagged: bool,
    },
    Crash {
        url: String,
    },
}

#[derive(Clone, Debug, Deserialize)]
struct Spec {
    dir: PortPath,
    #[serde(default)]
    state: Option<PortPath>,
    kind: Kind,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    manifest: Option<String>,
    #[serde(default)]
    folders: bool,
    #[serde(default)]
    section: Option<String>,
    #[serde(default)]
    default: Option<bool>,
    #[serde(default)]
    sources: Vec<SourceSpec>,
}

fn specs() -> &'static BTreeMap<String, Spec> {
    static SPECS: OnceLock<BTreeMap<String, Spec>> = OnceLock::new();
    SPECS.get_or_init(|| {
        serde_json::from_str(include_str!("../data/recompilation-mods.json")).unwrap_or_default()
    })
}

fn spec(slug: &str) -> Option<&'static Spec> {
    specs().get(slug).filter(|s| s.dir.pick().is_some())
}

pub fn has_mods(slug: &str) -> bool {
    spec(slug).is_some()
}

pub fn has_catalog(slug: &str) -> bool {
    spec(slug).is_some_and(|s| !s.sources.is_empty())
}

pub fn square_pictures(slug: &str) -> bool {
    spec(slug).is_some_and(|s| {
        !s.sources.is_empty()
            && s.sources
                .iter()
                .all(|source| matches!(source, SourceSpec::Thunderstore { .. }))
    })
}

fn resolve(path: &PortPath, install: &Path) -> Option<PathBuf> {
    let base = base_directory(install);
    path.pick().map(|t| resolve_path(t, &base, ""))
}

pub fn mods_dir(slug: &str, install: &Path) -> Option<PathBuf> {
    resolve(&spec(slug)?.dir, install)
}

#[derive(Clone, Debug, Default)]
pub struct Manifest {
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub enabled_by_default: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct LocalMod {
    pub key: String,
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
    pub enabled: bool,
    pub catalog: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Local {
    pub dir: PathBuf,
    pub mods: Vec<LocalMod>,
    pub ordered: bool,
    pub toggles: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub order: Vec<String>,
    pub enabled: BTreeMap<String, bool>,
    pub removed: Vec<String>,
}

fn text_of(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Array(items) => {
            let names: Vec<String> = items
                .iter()
                .filter_map(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Object(o) => o.get("name").and_then(Value::as_str).map(str::to_string),
                    _ => None,
                })
                .collect();
            (!names.is_empty()).then(|| names.join(", "))
        }
        _ => None,
    }
}

fn parse_manifest(bytes: &[u8]) -> Option<Manifest> {
    let text = String::from_utf8_lossy(bytes);
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let get = |keys: &[&str]| keys.iter().find_map(|k| text_of(value.get(*k)));
    Some(Manifest {
        id: get(&["id"]),
        name: get(&["display_name", "name", "title"]),
        version: get(&["version"]),
        author: get(&["authors", "author"]),
        enabled_by_default: value
            .get("enabled_by_default")
            .or_else(|| value.get("defaultEnabled"))
            .and_then(Value::as_bool),
    })
}

fn zip_manifest(path: &Path, name: &str) -> Option<Manifest> {
    let file = fs::File::open(path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let mut best: Option<(usize, usize)> = None;
    for i in 0..archive.len() {
        let Ok(entry) = archive.by_index(i) else {
            continue;
        };
        let Ok(entry_name) = entry.name() else {
            continue;
        };
        let entry_name = entry_name.replace('\\', "/");
        if entry_name.rsplit('/').next() == Some(name) {
            let depth = entry_name.matches('/').count();
            if best.is_none_or(|(_, d)| depth < d) {
                best = Some((i, depth));
            }
        }
    }
    let (index, _) = best?;
    let entry = archive.by_index(index).ok()?;
    limited_manifest(entry)
}

fn limited_manifest(source: impl Read) -> Option<Manifest> {
    let mut bytes = Vec::new();
    source
        .take(MANIFEST_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MANIFEST_MAX_BYTES {
        return None;
    }
    parse_manifest(&bytes)
}

fn read_manifest(path: &Path, name: Option<&str>) -> Manifest {
    let name = name.unwrap_or("mod.json");
    if path.is_dir() {
        return fs::File::open(path.join(name))
            .ok()
            .and_then(limited_manifest)
            .unwrap_or_default();
    }
    zip_manifest(path, name).unwrap_or_default()
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

struct Entry {
    key: String,
    path: PathBuf,
    disabled_suffix: bool,
}

fn scan(spec: &Spec, dir: &Path) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in read.flatten() {
        let raw = item.file_name().to_string_lossy().into_owned();
        if raw.starts_with('.') {
            continue;
        }
        let (key, disabled_suffix) = match raw.strip_suffix(DISABLED) {
            Some(stem) if spec.kind == Kind::Suffix => (stem.to_string(), true),
            _ => (raw.clone(), false),
        };
        let path = item.path();
        let wanted = if path.is_dir() {
            spec.folders
                || spec
                    .manifest
                    .as_deref()
                    .is_some_and(|m| path.join(m).is_file())
        } else {
            spec.files.iter().any(|e| *e == extension(&key))
        };
        if wanted {
            entries.push(Entry {
                key,
                path,
                disabled_suffix,
            });
        }
    }
    entries.sort_by_key(|e| e.key.to_lowercase());
    entries
}

fn read_json(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_else(|| json!({}))
}

fn read_existing(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{UNREADABLE_STATE}: {e}")),
    }
}

fn load_json(path: &Path) -> Result<Value, String> {
    let text = read_existing(path)?.unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str::<Value>(text)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| UNREADABLE_STATE.to_string())
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let bom = read_existing(path)?.is_some_and(|t| t.starts_with('\u{feff}'));
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let text = if bom { format!("\u{feff}{text}") } else { text };
    write_atomically(path, text.as_bytes()).map_err(|e| e.to_string())
}

fn check_state(spec: &Spec, install: &Path) -> Result<(), String> {
    let Some(path) = spec.state.as_ref().and_then(|s| resolve(s, install)) else {
        return Ok(());
    };
    match spec.kind {
        Kind::N64 | Kind::OrderJson | Kind::ActiveList | Kind::OptionFlags => {
            load_json(&path).map(|_| ())
        }
        Kind::Flags => read_existing(&path).map(|_| ()),
        _ => Ok(()),
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn read_flags(path: &Path, section: Option<&str>) -> BTreeMap<String, bool> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut current: Option<String> = None;
    let mut flags = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(name.trim().to_string());
            continue;
        }
        if section.is_some() && current.as_deref() != section {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let value = value.trim();
            flags.insert(
                key.trim().to_string(),
                value == "1" || value.eq_ignore_ascii_case("true"),
            );
        }
    }
    flags
}

fn write_flags(
    path: &Path,
    section: Option<&str>,
    set: &BTreeMap<String, bool>,
    removed: &BTreeSet<String>,
) -> Result<(), String> {
    let text = read_existing(path)?.unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut current: Option<String> = None;
    let mut section_end: Option<usize> = if section.is_none() {
        Some(lines.len())
    } else {
        None
    };
    let mut seen = BTreeSet::new();
    let mut keep = Vec::new();
    for line in lines.drain(..) {
        let trimmed = line.trim().to_string();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(name.trim().to_string());
            keep.push(line);
            if current.as_deref() == section {
                section_end = Some(keep.len());
            }
            continue;
        }
        let in_section = section.is_none() || current.as_deref() == section;
        if in_section && let Some((key, _)) = trimmed.split_once('=') {
            let key = key.trim().to_string();
            if removed.contains(&key) {
                continue;
            }
            if let Some(on) = set.get(&key) {
                seen.insert(key.clone());
                keep.push(format!("{key}={}", if *on { 1 } else { 0 }));
                if section.is_some() {
                    section_end = Some(keep.len());
                }
                continue;
            }
        }
        keep.push(line);
        if in_section && section.is_some() && !trimmed.is_empty() {
            section_end = Some(keep.len());
        }
    }
    let missing: Vec<String> = set
        .iter()
        .filter(|(k, _)| !seen.contains(*k))
        .map(|(k, on)| format!("{k}={}", if *on { 1 } else { 0 }))
        .collect();
    if !missing.is_empty() {
        match (section, section_end) {
            (None, _) => keep.extend(missing),
            (Some(_), Some(at)) => {
                for (i, line) in missing.into_iter().enumerate() {
                    keep.insert(at + i, line);
                }
            }
            (Some(name), None) => {
                if keep.last().is_some_and(|l| !l.trim().is_empty()) {
                    keep.push(String::new());
                }
                keep.push(format!("[{name}]"));
                keep.extend(missing);
            }
        }
    }
    let mut out = keep.join("\n");
    out.push('\n');
    write_atomically(path, out.as_bytes()).map_err(|e| e.to_string())
}

#[derive(Clone, Debug, Default, serde::Serialize, Deserialize)]
pub struct Installed {
    pub version: Option<String>,
    pub name: String,
    pub keys: Vec<String>,
}

const UNREADABLE_STATE: &str = "the port's settings file can't be read";
const UNREADABLE_RECORD: &str = "the installed mods record can't be read";

static MODS_LOCK: Mutex<()> = Mutex::new(());

fn lock_mods() -> MutexGuard<'static, ()> {
    MODS_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn store_path(slug: &str, install: &Path) -> PathBuf {
    mods_dir(slug, install)
        .unwrap_or_else(|| install.to_path_buf())
        .join(STORE_FILE)
}

fn migrate_store(path: &Path, old: &Path) {
    if path == old || path.exists() || !old.exists() {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::rename(old, path).is_err() && fs::copy(old, path).is_ok() {
        let _ = fs::remove_file(old);
    }
}

pub fn installed(slug: &str, install: &Path) -> BTreeMap<String, Installed> {
    let path = store_path(slug, install);
    migrate_store(&path, &install.join(STORE_FILE));
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn load_installed(slug: &str, install: &Path) -> Result<BTreeMap<String, Installed>, String> {
    let path = store_path(slug, install);
    migrate_store(&path, &install.join(STORE_FILE));
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(format!("{UNREADABLE_RECORD}: {e}")),
    };
    serde_json::from_str(&text).map_err(|e| format!("{UNREADABLE_RECORD}: {e}"))
}

fn save_installed(
    slug: &str,
    install: &Path,
    store: &BTreeMap<String, Installed>,
) -> Result<(), String> {
    let path = store_path(slug, install);
    let text = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    write_atomically(&path, text.as_bytes()).map_err(|e| e.to_string())
}

pub fn list(slug: &str, install: &Path) -> Option<Local> {
    let spec = spec(slug)?;
    let dir = resolve(&spec.dir, install)?;
    let state_path = spec.state.as_ref().and_then(|s| resolve(s, install));
    let store = installed(slug, install);
    let owner = |key: &str| {
        store
            .iter()
            .find(|(_, v)| v.keys.iter().any(|k| k == key))
            .map(|(id, _)| id.clone())
    };
    let entries = scan(spec, &dir);
    let mut mods: Vec<LocalMod> = entries
        .iter()
        .map(|e| {
            let manifest = read_manifest(&e.path, spec.manifest.as_deref());
            let id = manifest.id.clone().unwrap_or_else(|| e.key.clone());
            LocalMod {
                key: e.key.clone(),
                name: manifest.name.clone().unwrap_or_else(|| {
                    let stem = Path::new(&e.key)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| e.key.clone());
                    if e.path.is_dir() { e.key.clone() } else { stem }
                }),
                version: manifest.version.clone(),
                author: manifest.author.clone(),
                enabled: match spec.kind {
                    Kind::Suffix => !e.disabled_suffix,
                    _ => manifest.enabled_by_default.unwrap_or(true),
                },
                catalog: owner(&e.key),
                id,
            }
        })
        .collect();
    let mut ordered = false;
    let toggles = spec.kind != Kind::Manual;
    match (spec.kind, state_path.as_deref()) {
        (Kind::N64, Some(path)) => {
            let state = read_json(path);
            let enabled = strings(state.get("enabled_mods"));
            let order = strings(state.get("mod_order"));
            for m in &mut mods {
                if order.contains(&m.id) {
                    m.enabled = enabled.contains(&m.id);
                }
            }
            sort_by(&mut mods, &order, |m| &m.id);
            ordered = true;
        }
        (Kind::OrderJson, Some(path)) => {
            let state = read_json(path);
            let disabled = strings(state.get("disabled"));
            let order = strings(state.get("order"));
            for m in &mut mods {
                m.enabled = !disabled.contains(&m.key);
            }
            sort_by(&mut mods, &order, |m| &m.key);
            ordered = true;
        }
        (Kind::Flags, Some(path)) => {
            let flags = read_flags(path, spec.section.as_deref());
            let default = spec.default.unwrap_or(true);
            for m in &mut mods {
                m.enabled = flags.get(&m.key).copied().unwrap_or(default);
            }
        }
        (Kind::ActiveList, Some(path)) => {
            let state = read_json(path);
            let configured = state
                .get("ModsConfigured")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let active = strings(state.get("ActiveMods"));
            for m in &mut mods {
                m.enabled = configured && active.contains(&m.id);
            }
        }
        (Kind::OptionFlags, Some(path)) => {
            let state = read_json(path);
            let options = state.get("options").cloned().unwrap_or_else(|| json!({}));
            for m in &mut mods {
                let key = format!("mods.{}.enabled", m.id);
                m.enabled = match options.get(&key) {
                    Some(Value::Bool(b)) => *b,
                    Some(Value::String(s)) => s == "true",
                    _ => m.enabled && read_manifest_default(spec, &dir, &m.key),
                };
            }
        }
        (Kind::Manual, _) => {
            for m in &mut mods {
                m.enabled = true;
            }
        }
        _ => {}
    }
    Some(Local {
        dir,
        mods,
        ordered,
        toggles,
    })
}

fn read_manifest_default(spec: &Spec, dir: &Path, key: &str) -> bool {
    read_manifest(&dir.join(key), spec.manifest.as_deref())
        .enabled_by_default
        .unwrap_or(false)
}

fn sort_by(mods: &mut [LocalMod], order: &[String], id: impl Fn(&LocalMod) -> &String) {
    mods.sort_by_key(|m| order.iter().position(|o| o == id(m)).unwrap_or(usize::MAX));
}

fn remove_path(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| e.to_string())
    } else if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

pub fn locked<T>(run: impl FnOnce() -> T) -> T {
    let _guard = lock_mods();
    run()
}

pub fn apply(slug: &str, install: &Path, changes: &Changes) -> Result<(), String> {
    let _guard = lock_mods();
    apply_locked(slug, install, changes)
}

fn apply_locked(slug: &str, install: &Path, changes: &Changes) -> Result<(), String> {
    let spec = spec(slug).ok_or("no mods")?;
    check_state(spec, install)?;
    load_installed(slug, install)?;
    let local = list(slug, install).ok_or("no mods")?;
    let state_path = spec.state.as_ref().and_then(|s| resolve(s, install));
    let removed: BTreeSet<String> = changes.removed.iter().cloned().collect();
    let by_key: HashMap<&str, &LocalMod> = local.mods.iter().map(|m| (m.key.as_str(), m)).collect();
    let enabled_of = |m: &LocalMod| changes.enabled.get(&m.key).copied().unwrap_or(m.enabled);
    let order: Vec<&LocalMod> = if changes.order.is_empty() {
        local.mods.iter().collect()
    } else {
        let mut out: Vec<&LocalMod> = changes
            .order
            .iter()
            .filter_map(|k| by_key.get(k.as_str()).copied())
            .collect();
        for m in &local.mods {
            if !out.iter().any(|o| o.key == m.key) {
                out.push(m);
            }
        }
        out
    };
    let kept: Vec<&LocalMod> = order
        .iter()
        .copied()
        .filter(|m| !removed.contains(&m.key))
        .collect();
    for key in &removed {
        let path = local.dir.join(key);
        remove_path(&path)?;
        remove_path(&local.dir.join(format!("{key}{DISABLED}")))?;
    }
    match (spec.kind, state_path.as_deref()) {
        (Kind::Suffix, _) => {
            for m in &kept {
                let on = enabled_of(m);
                if on == m.enabled {
                    continue;
                }
                let live = local.dir.join(&m.key);
                let off = local.dir.join(format!("{}{DISABLED}", m.key));
                let (from, to) = if on { (off, live) } else { (live, off) };
                fs::rename(&from, &to).map_err(|e| e.to_string())?;
            }
        }
        (Kind::N64, Some(path)) => {
            let mut state = load_json(path)?;
            let removed_ids: BTreeSet<String> = local
                .mods
                .iter()
                .filter(|m| removed.contains(&m.key))
                .map(|m| m.id.clone())
                .collect();
            let mut order_ids: Vec<String> = kept.iter().map(|m| m.id.clone()).collect();
            for id in strings(state.get("mod_order")) {
                if !order_ids.contains(&id) && !removed_ids.contains(&id) {
                    order_ids.push(id);
                }
            }
            let mut enabled: Vec<String> = strings(state.get("enabled_mods"))
                .into_iter()
                .filter(|id| !removed_ids.contains(id) && !kept.iter().any(|m| &m.id == id))
                .collect();
            for m in &kept {
                if enabled_of(m) {
                    enabled.push(m.id.clone());
                }
            }
            let object = state.as_object_mut().ok_or("bad mods.json")?;
            object.insert("mod_order".into(), json!(order_ids));
            object.insert("enabled_mods".into(), json!(enabled));
            write_json(path, &state)?;
        }
        (Kind::OrderJson, Some(path)) => {
            let mut state = load_json(path)?;
            let object = state.as_object_mut().ok_or("bad mods.json")?;
            object.insert(
                "order".into(),
                json!(kept.iter().map(|m| m.key.clone()).collect::<Vec<_>>()),
            );
            object.insert(
                "disabled".into(),
                json!(
                    kept.iter()
                        .filter(|m| !enabled_of(m))
                        .map(|m| m.key.clone())
                        .collect::<Vec<_>>()
                ),
            );
            write_json(path, &state)?;
        }
        (Kind::Flags, Some(path)) => {
            let set: BTreeMap<String, bool> = kept
                .iter()
                .map(|m| (m.key.clone(), enabled_of(m)))
                .collect();
            write_flags(path, spec.section.as_deref(), &set, &removed)?;
        }
        (Kind::ActiveList, Some(path)) => {
            let mut state = load_json(path)?;
            let object = state.as_object_mut().ok_or("bad settings.json")?;
            object.insert("ModsConfigured".into(), json!(true));
            object.insert(
                "ActiveMods".into(),
                json!(
                    kept.iter()
                        .filter(|m| enabled_of(m))
                        .map(|m| m.id.clone())
                        .collect::<Vec<_>>()
                ),
            );
            write_json(path, &state)?;
        }
        (Kind::OptionFlags, Some(path)) => {
            let mut state = load_json(path)?;
            let object = state.as_object_mut().ok_or("bad settings.json")?;
            let options = object
                .entry("options")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .ok_or("bad settings.json")?;
            for m in &kept {
                options.insert(format!("mods.{}.enabled", m.id), json!(enabled_of(m)));
            }
            write_json(path, &state)?;
        }
        _ => {}
    }
    if !removed.is_empty() {
        let mut store = load_installed(slug, install)?;
        for entry in store.values_mut() {
            entry.keys.retain(|k| !removed.contains(k));
        }
        store.retain(|_, v| !v.keys.is_empty());
        save_installed(slug, install, &store)?;
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub struct CatalogMod {
    pub key: String,
    pub source: &'static str,
    pub name: String,
    pub author: String,
    pub author_avatar: Option<String>,
    pub category: Option<String>,
    pub summary: String,
    pub description: Option<String>,
    pub images: Vec<String>,
    pub thumbs: Vec<String>,
    pub likes: Option<u64>,
    pub downloads: Option<u64>,
    pub views: Option<u64>,
    pub size: Option<u64>,
    pub version: Option<String>,
    pub updated: Option<i64>,
    pub created: Option<i64>,
    pub page_url: Option<String>,
    pub download_url: Option<String>,
    pub file_name: Option<String>,
    pub dependencies: Vec<String>,
    pub folder: Option<String>,
    pub sha256: Option<String>,
    pub order: usize,
}

type CatalogCache = Mutex<HashMap<String, (Instant, Vec<CatalogMod>)>>;

fn catalog_cache() -> &'static CatalogCache {
    static CACHE: OnceLock<CatalogCache> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn get_json(client: &Client, url: &str) -> Result<Value, String> {
    client
        .get(url)
        .header("Accept", "application/json")
        .timeout(REQUEST_TIMEOUT)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .json::<Value>()
        .map_err(|e| e.to_string())
}

fn get_text(client: &Client, url: &str) -> Result<String, String> {
    client
        .get(url)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .text()
        .map_err(|e| e.to_string())
}

fn str_at(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn timestamp(text: Option<&str>) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text?)
        .ok()
        .map(|d| d.timestamp())
}

fn pretty_name(name: &str) -> String {
    name.replace('_', " ")
}

fn thunderstore(client: &Client, community: &str) -> Result<Vec<CatalogMod>, String> {
    let url = format!("https://thunderstore.io/c/{community}/api/v1/package/");
    let list = get_json(client, &url)?;
    let mut out = Vec::new();
    for package in list.as_array().into_iter().flatten() {
        if package["is_deprecated"].as_bool() == Some(true)
            || package["has_nsfw_content"].as_bool() == Some(true)
        {
            continue;
        }
        let Some(latest) = package["versions"].as_array().and_then(|v| v.first()) else {
            continue;
        };
        let full = str_at(package, "/full_name").unwrap_or_default();
        let downloads: u64 = package["versions"]
            .as_array()
            .map(|v| v.iter().filter_map(|x| x["downloads"].as_u64()).sum())
            .unwrap_or(0);
        let name = str_at(package, "/name").unwrap_or_default();
        let version = str_at(latest, "/version_number");
        let icon = str_at(latest, "/icon");
        out.push(CatalogMod {
            key: format!("thunderstore:{full}"),
            source: "thunderstore",
            name: pretty_name(&name),
            author: str_at(package, "/owner").unwrap_or_default(),
            category: package["categories"]
                .as_array()
                .and_then(|c| c.first())
                .and_then(Value::as_str)
                .map(str::to_string),
            summary: str_at(latest, "/description").unwrap_or_default(),
            images: icon.clone().into_iter().collect(),
            thumbs: icon.into_iter().collect(),
            likes: package["rating_score"].as_u64(),
            downloads: Some(downloads),
            size: latest["file_size"].as_u64(),
            file_name: Some(format!(
                "{full}-{}.zip",
                version.clone().unwrap_or_default()
            )),
            version,
            updated: timestamp(package["date_updated"].as_str()),
            created: timestamp(package["date_created"].as_str()),
            page_url: str_at(package, "/package_url"),
            download_url: str_at(latest, "/download_url"),
            dependencies: strings(latest.get("dependencies")),
            ..Default::default()
        });
    }
    Ok(out)
}

fn gamebanana_page(client: &Client, game: u64, page: usize) -> Result<Value, String> {
    get_json(
        client,
        &format!(
            "https://gamebanana.com/apiv11/Mod/Index?_nPerpage=50&_nPage={page}&_aFilters%5BGeneric_Game%5D={game}&_sSort=Generic_MostLiked"
        ),
    )
}

fn gamebanana(client: &Client, game: u64) -> Result<(Vec<CatalogMod>, bool), String> {
    let first = gamebanana_page(client, game, 1)?;
    let total = first
        .pointer("/_aMetadata/_nRecordCount")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let pages = total.div_ceil(50).clamp(1, GAMEBANANA_PAGES);
    let mut values = vec![first];
    let mut complete = true;
    if pages > 1 {
        let rest: Vec<Result<Value, String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (2..=pages)
                .map(|page| scope.spawn(move || gamebanana_page(client, game, page)))
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err("page worker panicked".into()))
                })
                .collect()
        });
        for (i, page) in rest.into_iter().enumerate() {
            match page {
                Ok(value) => values.push(value),
                Err(e) => {
                    log::warn!("recompilation mods: GameBanana page {} failed: {e}", i + 2);
                    complete = false;
                }
            }
        }
    }
    let mut out = Vec::new();
    for value in values {
        for record in value["_aRecords"].as_array().into_iter().flatten() {
            if record["_bHasContentRatings"].as_bool() == Some(true)
                || record["_sModelName"].as_str() != Some("Mod")
            {
                continue;
            }
            let id = record["_idRow"].as_u64().unwrap_or(0);
            let mut images = Vec::new();
            let mut thumbs = Vec::new();
            for image in record
                .pointer("/_aPreviewMedia/_aImages")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let (Some(base), Some(file)) =
                    (str_at(image, "/_sBaseUrl"), str_at(image, "/_sFile"))
                else {
                    continue;
                };
                images.push(format!("{base}/{file}"));
                let small = str_at(image, "/_sFile530")
                    .or_else(|| str_at(image, "/_sFile220"))
                    .unwrap_or(file);
                thumbs.push(format!("{base}/{small}"));
            }
            out.push(CatalogMod {
                key: format!("gamebanana:{id}"),
                source: "gamebanana",
                name: str_at(record, "/_sName").unwrap_or_default(),
                author: str_at(record, "/_aSubmitter/_sName").unwrap_or_default(),
                author_avatar: str_at(record, "/_aSubmitter/_sAvatarUrl"),
                category: str_at(record, "/_aRootCategory/_sName"),
                images,
                thumbs,
                likes: record["_nLikeCount"].as_u64(),
                views: record["_nViewCount"].as_u64(),
                version: str_at(record, "/_sVersion"),
                updated: record["_tsDateUpdated"]
                    .as_i64()
                    .filter(|t| *t > 0)
                    .or_else(|| record["_tsDateModified"].as_i64()),
                created: record["_tsDateAdded"].as_i64(),
                page_url: str_at(record, "/_sProfileUrl"),
                ..Default::default()
            });
        }
    }
    Ok((out, complete))
}

fn dk64(client: &Client, url: &str) -> Result<Vec<CatalogMod>, String> {
    let value = get_json(client, url)?;
    let mut out = Vec::new();
    for (name, item) in value.as_object().into_iter().flatten() {
        let id = str_at(item, "/id").unwrap_or_else(|| name.clone());
        let thumb = str_at(item, "/thumbnail_image");
        let download = str_at(item, "/file_url");
        out.push(CatalogMod {
            key: format!("dk64:{id}"),
            source: "dk64",
            name: name.clone(),
            author: str_at(item, "/authors").unwrap_or_default(),
            category: item["tags"]
                .as_array()
                .and_then(|t| t.first())
                .and_then(Value::as_str)
                .map(capitalize),
            summary: str_at(item, "/short_description").unwrap_or_default(),
            description: str_at(item, "/description"),
            images: thumb.clone().into_iter().collect(),
            thumbs: thumb.into_iter().collect(),
            version: str_at(item, "/version"),
            file_name: download
                .as_deref()
                .and_then(|u| u.rsplit('/').next())
                .map(str::to_string),
            download_url: download,
            ..Default::default()
        });
    }
    Ok(out)
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn gen1(
    client: &Client,
    url: &str,
    games: &[String],
    untagged: bool,
) -> Result<Vec<CatalogMod>, String> {
    let value = get_json(client, url)?;
    let root = url.rsplit_once("/data/").map(|(r, _)| r).unwrap_or(url);
    let absolute = |path: String| {
        if path.starts_with("http") {
            path
        } else {
            format!("{root}/{}", path.trim_start_matches('/'))
        }
    };
    let mut out = Vec::new();
    for item in value["mods"].as_array().into_iter().flatten() {
        let Some(id) = str_at(item, "/id") else {
            continue;
        };
        if !games.is_empty() {
            let tags: Vec<String> = item["games"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_lowercase)
                .collect();
            let fits = if tags.is_empty() {
                untagged
            } else {
                tags.iter().any(|t| games.contains(t))
            };
            if !fits {
                continue;
            }
        }
        let thumb = str_at(item, "/thumbnail").map(absolute);
        out.push(CatalogMod {
            key: format!("gen1:{id}"),
            source: "gen1",
            name: str_at(item, "/title").unwrap_or_else(|| id.clone()),
            author: str_at(item, "/author").unwrap_or_default(),
            category: item["categories"]
                .as_array()
                .and_then(|c| c.first())
                .and_then(Value::as_str)
                .map(|c| capitalize(&c.to_lowercase())),
            summary: str_at(item, "/summary").unwrap_or_default(),
            images: thumb.clone().into_iter().collect(),
            thumbs: thumb.into_iter().collect(),
            downloads: item.pointer("/downloads/total").and_then(Value::as_u64),
            size: item.pointer("/latest/zip/size").and_then(Value::as_u64),
            version: str_at(item, "/latest/version").or_else(|| str_at(item, "/version")),
            updated: timestamp(item.pointer("/latest/published_at").and_then(Value::as_str)),
            page_url: str_at(item, "/repo"),
            download_url: str_at(item, "/latest/zip/url").or_else(|| str_at(item, "/downloadURL")),
            file_name: str_at(item, "/latest/zip/name"),
            description: str_at(item, "/description_url").map(absolute),
            folder: str_at(item, "/folder"),
            ..Default::default()
        });
    }
    Ok(out)
}

fn version_key(version: &str) -> Vec<u64> {
    version
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

fn at_least(have: &str, need: &str) -> bool {
    let (mut have, mut need) = (version_key(have), version_key(need));
    let len = have.len().max(need.len());
    have.resize(len, 0);
    need.resize(len, 0);
    have >= need
}

fn key_present(dir: &Path, key: &str) -> bool {
    dir.join(key).exists() || dir.join(format!("{key}{DISABLED}")).exists()
}

pub fn files_present(entry: &Installed, dir: &Path) -> bool {
    entry.keys.iter().any(|k| key_present(dir, k))
}

fn files_complete(entry: &Installed, dir: &Path) -> bool {
    !entry.keys.is_empty() && entry.keys.iter().all(|k| key_present(dir, k))
}

fn dependency_met(dep: &CatalogMod, store: &BTreeMap<String, Installed>) -> bool {
    let Some(entry) = store.get(&dep.key) else {
        return false;
    };
    match (dep.source, entry.version.as_deref(), dep.version.as_deref()) {
        ("thunderstore", Some(have), Some(need)) => at_least(have, need),
        ("thunderstore", None, Some(_)) => false,
        _ => true,
    }
}

fn crash(client: &Client, url: &str) -> Result<Vec<CatalogMod>, String> {
    let value = get_json(client, url)?;
    if value["schemaVersion"].as_u64().unwrap_or(0) > 1 {
        return Ok(Vec::new());
    }
    let platform = if cfg!(windows) { "windows" } else { "linux" };
    let mut out = Vec::new();
    for item in value["mods"].as_array().into_iter().flatten() {
        let Some(id) = str_at(item, "/id") else {
            continue;
        };
        if item["noGameData"].as_bool() != Some(true) {
            continue;
        }
        let pick = item["versions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| {
                let download = v["downloads"].as_array()?.iter().find(|d| {
                    d["platforms"]
                        .as_array()
                        .is_none_or(|p| p.is_empty() || p.iter().any(|x| x == platform))
                })?;
                Some((v, download))
            })
            .max_by_key(|(v, _)| version_key(v["version"].as_str().unwrap_or_default()));
        let Some((version, download)) = pick else {
            continue;
        };
        let icon = str_at(item, "/iconUrl");
        let shots: Vec<String> = item["screenshots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        let images: Vec<String> = if shots.is_empty() {
            icon.clone().into_iter().collect()
        } else {
            shots
        };
        out.push(CatalogMod {
            key: format!("crash:{id}"),
            source: "crash",
            name: str_at(item, "/name").unwrap_or_else(|| id.clone()),
            author: str_at(item, "/author").unwrap_or_default(),
            category: str_at(item, "/category").map(|c| capitalize(&c.to_lowercase())),
            summary: str_at(item, "/description").unwrap_or_default(),
            thumbs: images.clone(),
            images,
            size: download["size"].as_u64(),
            version: str_at(version, "/version"),
            page_url: str_at(item, "/homepage"),
            download_url: str_at(download, "/url"),
            dependencies: version["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|d| format!("crash:{d}"))
                .collect(),
            folder: Some(id),
            sha256: str_at(download, "/sha256").map(|h| h.to_lowercase()),
            ..Default::default()
        });
    }
    Ok(out)
}

pub fn catalog(client: &Client, slug: &str) -> Result<Vec<CatalogMod>, String> {
    let spec = spec(slug).ok_or("no mods")?;
    if let Some((at, mods)) = catalog_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(slug)
        && at.elapsed() < CATALOG_TTL
    {
        return Ok(mods.clone());
    }
    let mut all = Vec::new();
    let mut error = None;
    let mut complete = true;
    for source in &spec.sources {
        let result = match source {
            SourceSpec::Thunderstore { community } => {
                thunderstore(client, community).map(|m| (m, true))
            }
            SourceSpec::Gamebanana { game } => gamebanana(client, *game),
            SourceSpec::Dk64 { url } => dk64(client, url).map(|m| (m, true)),
            SourceSpec::Gen1 {
                url,
                games,
                untagged,
            } => gen1(client, url, games, *untagged).map(|m| (m, true)),
            SourceSpec::Crash { url } => crash(client, url).map(|m| (m, true)),
        };
        match result {
            Ok((mods, whole)) => {
                all.extend(mods);
                complete &= whole;
            }
            Err(e) => {
                log::warn!("recompilation mods: source failed: {e}");
                complete = false;
                error = Some(e);
            }
        }
    }
    if all.is_empty()
        && let Some(e) = error
    {
        return Err(e);
    }
    for (i, m) in all.iter_mut().enumerate() {
        m.order = i;
    }
    if complete {
        catalog_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(slug.to_string(), (Instant::now(), all.clone()));
    }
    Ok(all)
}

pub fn html_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        match name {
            "br" | "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "tr" | "ul" | "ol" => {
                out.push('\n')
            }
            "li" if !tag.starts_with('/') => out.push_str("\n• "),
            _ => {}
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    tidy(&decoded)
}

fn tidy(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut blank = 0;
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            blank += 1;
            if blank == 1 && !lines.is_empty() {
                lines.push(String::new());
            }
            continue;
        }
        blank = 0;
        lines.push(line);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

pub fn markdown_text(markdown: &str) -> String {
    let mut out = Vec::new();
    let mut fenced = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut line = trimmed.trim_start_matches('#').trim().to_string();
        while let Some(start) = line.find("![") {
            let Some(close) = line[start..].find(')') else {
                break;
            };
            line.replace_range(start..start + close + 1, "");
        }
        let mut from = 0;
        while let Some(found) = line[from..].find("](") {
            let mid = from + found;
            let Some(start) = line[..mid].rfind('[') else {
                break;
            };
            let Some(close) = line[mid..].find(')') else {
                break;
            };
            let label = line[start + 1..mid].to_string();
            line.replace_range(start..mid + close + 1, &label);
            from = start + label.len();
        }
        let line = line.replace("**", "").replace("__", "").replace('`', "");
        let line = if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            format!("• {item}")
        } else {
            line
        };
        out.push(line);
    }
    html_text(&out.join("\n"))
}

#[derive(Clone, Debug, Default)]
pub struct Details {
    pub description: Option<String>,
    pub downloads: Option<u64>,
    pub size: Option<u64>,
    pub download_url: Option<String>,
    pub file_name: Option<String>,
}

fn pick_file<'a>(files: &'a [Value], wanted: &[String]) -> Option<&'a Value> {
    let newest = |list: Vec<&'a Value>| {
        list.into_iter()
            .max_by_key(|f| f["_tsDateAdded"].as_i64().unwrap_or(0))
    };
    let matching: Vec<&Value> = files
        .iter()
        .filter(|f| str_at(f, "/_sFile").is_some_and(|name| wanted.contains(&extension(&name))))
        .collect();
    newest(matching).or_else(|| newest(files.iter().collect()))
}

pub fn details(client: &Client, slug: &str, item: &CatalogMod) -> Details {
    match item.source {
        "gamebanana" => {
            let id = item.key.trim_start_matches("gamebanana:");
            let Ok(page) = get_json(
                client,
                &format!("https://gamebanana.com/apiv11/Mod/{id}/ProfilePage"),
            ) else {
                return Details::default();
            };
            let wanted = spec(slug).map(|s| s.files.as_slice()).unwrap_or_default();
            let files = page["_aFiles"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            let file = pick_file(files, wanted).cloned();
            Details {
                description: str_at(&page, "/_sText")
                    .map(|h| html_text(&h))
                    .or_else(|| str_at(&page, "/_sDescription")),
                downloads: page["_nDownloadCount"].as_u64(),
                size: file.as_ref().and_then(|f| f["_nFilesize"].as_u64()),
                download_url: file.as_ref().and_then(|f| str_at(f, "/_sDownloadUrl")),
                file_name: file.as_ref().and_then(|f| str_at(f, "/_sFile")),
            }
        }
        "thunderstore" => {
            let full = item.key.trim_start_matches("thunderstore:");
            let readme = full.split_once('-').and_then(|(owner, name)| {
                let version = item.version.as_deref()?;
                get_json(
                    client,
                    &format!(
                        "https://thunderstore.io/api/experimental/package/{owner}/{name}/{version}/readme/"
                    ),
                )
                .ok()
            });
            Details {
                description: readme
                    .and_then(|r| str_at(&r, "/markdown"))
                    .map(|m| markdown_text(&m))
                    .filter(|t| !t.is_empty()),
                ..Default::default()
            }
        }
        "gen1" => Details {
            description: item
                .description
                .as_deref()
                .and_then(|url| get_text(client, url).ok())
                .map(|m| markdown_text(&m))
                .filter(|t| !t.is_empty()),
            ..Default::default()
        },
        _ => Details::default(),
    }
}

fn download(
    client: &Client,
    url: &str,
    to: &Path,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<(), String> {
    let mut response = client
        .get(url)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let total = response.content_length();
    if total.is_some_and(|t| t > DOWNLOAD_MAX_BYTES) {
        return Err("the download is too large".into());
    }
    let mut file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        let read = response.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).map_err(|e| e.to_string())?;
        done += read as u64;
        if done > DOWNLOAD_MAX_BYTES {
            return Err("the download is too large".into());
        }
        progress(done, total);
    }
    Ok(())
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "mod".to_string()
    } else {
        cleaned
    }
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let kind = fs::symlink_metadata(from)
        .map_err(|e| e.to_string())?
        .file_type();
    if kind.is_symlink() {
        Ok(())
    } else if kind.is_dir() {
        fs::create_dir_all(to).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to).map(|_| ()).map_err(|e| e.to_string())
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            out.push(path.clone());
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn claim(name: &str, taken: &BTreeSet<String>) -> Result<(), String> {
    if taken.contains(name) {
        Err(format!("{name} belongs to another installed mod"))
    } else {
        Ok(())
    }
}

fn owned_keys(store: &BTreeMap<String, Installed>, key: &str) -> BTreeSet<String> {
    store
        .get(key)
        .map(|v| v.keys.iter().cloned().collect())
        .unwrap_or_default()
}

fn taken_keys(store: &BTreeMap<String, Installed>, key: &str) -> BTreeSet<String> {
    store
        .iter()
        .filter(|(k, _)| k.as_str() != key)
        .flat_map(|(_, v)| v.keys.iter().cloned())
        .collect()
}

struct Placement {
    source: PathBuf,
    name: String,
    tree: bool,
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn plan(spec: &Spec, file: &Path, work: &Path, fallback: &str) -> Result<Vec<Placement>, String> {
    let file_name = file_name_of(file);
    if spec.files.iter().any(|e| *e == extension(&file_name)) && extension(&file_name) != "zip" {
        return Ok(vec![Placement {
            source: file.to_path_buf(),
            name: file_name,
            tree: false,
        }]);
    }
    let out = work.join("out");
    let (entries, size) = hydra_archive::seven_zip::list_stats(file)?;
    if entries > EXTRACT_MAX_ENTRIES || size > EXTRACT_MAX_BYTES {
        return Err("the archive is too large to unpack".into());
    }
    hydra_archive::seven_zip::extract(file, &out, &[], &|_| {})?;
    let mut all = Vec::new();
    walk(&out, &mut all);
    let wanted: Vec<Placement> = all
        .iter()
        .filter(|p| p.is_file())
        .map(|p| Placement {
            source: p.clone(),
            name: file_name_of(p),
            tree: false,
        })
        .filter(|p| {
            spec.files.iter().any(|e| *e == extension(&p.name)) && extension(&p.name) != "zip"
        })
        .collect();
    if !wanted.is_empty() {
        return Ok(wanted);
    }
    if let Some(manifest) = spec.manifest.as_deref() {
        let roots: Vec<&PathBuf> = all
            .iter()
            .filter(|p| p.is_dir() && p.join(manifest).is_file())
            .collect();
        let roots: Vec<&PathBuf> = roots
            .iter()
            .copied()
            .filter(|p| !roots.iter().any(|q| q != p && p.starts_with(q)))
            .collect();
        if !roots.is_empty() {
            return Ok(roots
                .into_iter()
                .map(|root| Placement {
                    source: root.clone(),
                    name: if root == &out {
                        safe_name(fallback)
                    } else {
                        file_name_of(root)
                    },
                    tree: true,
                })
                .collect());
        }
        if out.join(manifest).is_file() {
            return Ok(vec![Placement {
                source: out,
                name: safe_name(fallback),
                tree: true,
            }]);
        }
    }
    if !spec.folders {
        return Err("no mod files in the download".into());
    }
    let top: Vec<PathBuf> = fs::read_dir(&out)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect();
    let (source, name) = match top.as_slice() {
        [only] if only.is_dir() => (only.clone(), file_name_of(only)),
        _ => (out.clone(), safe_name(fallback)),
    };
    Ok(vec![Placement {
        source,
        name,
        tree: true,
    }])
}

fn write_placement(item: &Placement, dest: &Path) -> Result<(), String> {
    if item.tree {
        remove_path(dest)?;
        copy_tree(&item.source, dest)
    } else {
        fs::copy(&item.source, dest)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

fn restore(dest: &Path, backup: &Path) {
    let _ = remove_path(dest);
    if backup.is_dir() {
        let _ = copy_tree(backup, dest);
    } else if backup.is_file() {
        let _ = fs::copy(backup, dest);
    }
}

fn apply_placements(
    items: &[Placement],
    dir: &Path,
    work: &Path,
    taken: &BTreeSet<String>,
    owned: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let mut seen = BTreeSet::new();
    for item in items {
        if !seen.insert(item.name.as_str()) {
            return Err(format!("the download has more than one {}", item.name));
        }
        claim(&item.name, taken)?;
        let present =
            dir.join(&item.name).exists() || dir.join(format!("{}{DISABLED}", item.name)).exists();
        if present && !owned.contains(&item.name) {
            return Err(format!(
                "{} already exists and was not installed by Hydra",
                item.name
            ));
        }
    }
    let backups = work.join("backup");
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let dest = dir.join(&item.name);
        let backup = backups.join(i.to_string());
        let result = (|| {
            if dest.exists() {
                fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
                if dest.is_dir() {
                    copy_tree(&dest, &backup)?;
                } else {
                    fs::copy(&dest, &backup).map_err(|e| e.to_string())?;
                }
            }
            done.push((dest.clone(), backup.clone()));
            write_placement(item, &dest)
        })();
        if let Err(e) = result {
            for (dest, backup) in done.iter().rev() {
                restore(dest, backup);
            }
            return Err(e);
        }
    }
    Ok(items.iter().map(|i| i.name.clone()).collect())
}

fn place(
    spec: &Spec,
    file: &Path,
    work: &Path,
    dir: &Path,
    fallback: &str,
    taken: &BTreeSet<String>,
    owned: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let items = plan(spec, file, work, fallback)?;
    apply_placements(&items, dir, work, taken, owned)
}

fn enable_new(spec: &Spec, install: &Path, dir: &Path, keys: &[String]) -> Result<(), String> {
    let Some(state) = spec.state.as_ref().and_then(|s| resolve(s, install)) else {
        return Ok(());
    };
    let ids: Vec<String> = keys
        .iter()
        .map(|k| {
            read_manifest(&dir.join(k), spec.manifest.as_deref())
                .id
                .unwrap_or_else(|| k.clone())
        })
        .collect();
    match spec.kind {
        Kind::N64 => {
            let mut value = load_json(&state)?;
            let mut order = strings(value.get("mod_order"));
            let mut enabled = strings(value.get("enabled_mods"));
            for id in &ids {
                if !order.contains(id) {
                    order.push(id.clone());
                }
                if !enabled.contains(id) {
                    enabled.push(id.clone());
                }
            }
            let object = value.as_object_mut().ok_or("bad mods.json")?;
            object.insert("mod_order".into(), json!(order));
            object.insert("enabled_mods".into(), json!(enabled));
            write_json(&state, &value)
        }
        Kind::OrderJson => {
            let mut value = load_json(&state)?;
            let mut order = strings(value.get("order"));
            let disabled: Vec<String> = strings(value.get("disabled"))
                .into_iter()
                .filter(|k| !keys.contains(k))
                .collect();
            for key in keys {
                if !order.contains(key) {
                    order.push(key.clone());
                }
            }
            let object = value.as_object_mut().ok_or("bad mods.json")?;
            object.insert("order".into(), json!(order));
            object.insert("disabled".into(), json!(disabled));
            write_json(&state, &value)
        }
        Kind::Flags => {
            let set: BTreeMap<String, bool> = keys.iter().map(|k| (k.clone(), true)).collect();
            write_flags(&state, spec.section.as_deref(), &set, &BTreeSet::new())
        }
        Kind::ActiveList => {
            let mut value = load_json(&state)?;
            let configured = value
                .get("ModsConfigured")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut active = if configured {
                strings(value.get("ActiveMods"))
            } else {
                Vec::new()
            };
            for id in &ids {
                if !active.contains(id) {
                    active.push(id.clone());
                }
            }
            let object = value.as_object_mut().ok_or("bad settings.json")?;
            object.insert("ModsConfigured".into(), json!(true));
            object.insert("ActiveMods".into(), json!(active));
            write_json(&state, &value)
        }
        Kind::OptionFlags => {
            let mut value = load_json(&state)?;
            let object = value.as_object_mut().ok_or("bad settings.json")?;
            let options: &mut Map<String, Value> = object
                .entry("options")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .ok_or("bad settings.json")?;
            for id in &ids {
                options.insert(format!("mods.{id}.enabled"), json!(true));
            }
            write_json(&state, &value)
        }
        _ => Ok(()),
    }
}

fn thunderstore_dependency(full: &str) -> Option<CatalogMod> {
    let (package, version) = full.rsplit_once('-')?;
    let (owner, name) = package.split_once('-')?;
    Some(CatalogMod {
        key: format!("thunderstore:{package}"),
        source: "thunderstore",
        name: pretty_name(name),
        version: Some(version.to_string()),
        download_url: Some(format!(
            "https://thunderstore.io/package/download/{owner}/{name}/{version}/"
        )),
        file_name: Some(format!("{package}-{version}.zip")),
        ..Default::default()
    })
}

fn check_size(file: &Path, item: &CatalogMod) -> Result<(), String> {
    let Some(expected) = item.size.filter(|_| item.source == "crash") else {
        return Ok(());
    };
    let actual = fs::metadata(file).map_err(|e| e.to_string())?.len();
    if actual == expected {
        Ok(())
    } else {
        Err("size mismatch".into())
    }
}

fn check_sha256(file: &Path, expected: Option<&str>) -> Result<(), String> {
    use sha2::Digest;
    let Some(expected) = expected else {
        return Ok(());
    };
    let mut reader = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut hasher = sha2::Sha256::new();
    std::io::copy(&mut reader, &mut hasher).map_err(|e| e.to_string())?;
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if digest == expected {
        Ok(())
    } else {
        Err("checksum mismatch".into())
    }
}

fn thunderstore_requirements(client: &Client, dep: &CatalogMod) -> Result<Vec<String>, String> {
    let (owner, name) = dep
        .key
        .trim_start_matches("thunderstore:")
        .split_once('-')
        .ok_or("bad dependency")?;
    let version = dep.version.as_deref().ok_or("bad dependency")?;
    let value = get_json(
        client,
        &format!("https://thunderstore.io/api/experimental/package/{owner}/{name}/{version}/"),
    )?;
    Ok(strings(value.get("dependencies")))
}

type Lookup<'a> = &'a dyn Fn(&str) -> Result<Option<CatalogMod>, String>;
type Needs<'a> = &'a dyn Fn(&CatalogMod) -> bool;
type Expand<'a> = &'a dyn Fn(CatalogMod) -> Result<CatalogMod, String>;

fn newer(candidate: &CatalogMod, current: &CatalogMod) -> bool {
    match (candidate.version.as_deref(), current.version.as_deref()) {
        (Some(a), Some(b)) => !at_least(b, a),
        _ => false,
    }
}

fn resolve_dependencies(
    item: &CatalogMod,
    lookup: Lookup,
    needs: Needs,
    expand: Expand,
    visiting: &mut BTreeSet<String>,
    out: &mut Vec<CatalogMod>,
) -> Result<(), String> {
    for dependency in &item.dependencies {
        let Some(dep) = lookup(dependency)? else {
            continue;
        };
        if !needs(&dep) || visiting.contains(&dep.key) {
            continue;
        }
        match out.iter().position(|m| m.key == dep.key) {
            Some(i) if newer(&dep, &out[i]) => {
                out.remove(i);
            }
            Some(_) => continue,
            None => {}
        }
        let dep = expand(dep)?;
        visiting.insert(dep.key.clone());
        let resolved = resolve_dependencies(&dep, lookup, needs, expand, visiting, out);
        visiting.remove(&dep.key);
        resolved?;
        out.push(dep);
    }
    Ok(())
}

pub fn install(
    client: &Client,
    slug: &str,
    install: &Path,
    item: &CatalogMod,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<(), String> {
    let spec = spec(slug).ok_or("no mods")?;
    let dir = resolve(&spec.dir, install).ok_or("no mods folder")?;
    let lookup = |dependency: &str| -> Result<Option<CatalogMod>, String> {
        if dependency.starts_with("BepInEx") {
            return Ok(None);
        }
        if dependency.starts_with("crash:") {
            return catalog(client, slug)?
                .into_iter()
                .find(|m| m.key == dependency)
                .map(Some)
                .ok_or_else(|| format!("missing dependency {dependency}"));
        }
        thunderstore_dependency(dependency)
            .map(Some)
            .ok_or_else(|| format!("unknown dependency {dependency}"))
    };
    check_state(spec, install)?;
    load_installed(slug, install)?;
    let present = |dep: &CatalogMod| {
        let store = installed(slug, install);
        store
            .get(&dep.key)
            .is_some_and(|entry| files_complete(entry, &dir))
            && dependency_met(dep, &store)
    };
    let keep_off = {
        let store = installed(slug, install);
        let off = disabled_keys(slug, install, &item.key);
        store
            .get(&item.key)
            .is_some_and(|old| !old.keys.is_empty() && old.keys.iter().all(|k| off.contains(k)))
    };
    let needs = |dep: &CatalogMod| {
        !present(dep) || (!keep_off && !disabled_keys(slug, install, &dep.key).is_empty())
    };
    let expand = |mut dep: CatalogMod| {
        if dep.source == "thunderstore" && dep.dependencies.is_empty() {
            dep.dependencies = thunderstore_requirements(client, &dep)?;
        }
        Ok(dep)
    };
    let mut visiting = BTreeSet::from([item.key.clone()]);
    let mut pending = Vec::new();
    resolve_dependencies(item, &lookup, &needs, &expand, &mut visiting, &mut pending)?;
    for dep in &pending {
        if !present(dep) {
            install_one(client, slug, spec, install, &dir, dep, &|_, _| {})?;
        }
        if !keep_off {
            enable_mod(slug, install, &dep.key)?;
        }
    }
    install_one(client, slug, spec, install, &dir, item, progress)
}

fn disabled_keys(slug: &str, install: &Path, key: &str) -> Vec<String> {
    let store = installed(slug, install);
    store
        .get(key)
        .zip(list(slug, install))
        .map(|(entry, local)| {
            local
                .mods
                .into_iter()
                .filter(|m| !m.enabled && entry.keys.contains(&m.key))
                .map(|m| m.key)
                .collect()
        })
        .unwrap_or_default()
}

fn enable_mod(slug: &str, install: &Path, key: &str) -> Result<(), String> {
    let _guard = lock_mods();
    let off = disabled_keys(slug, install, key);
    if off.is_empty() {
        return Ok(());
    }
    let changes = Changes {
        enabled: off.into_iter().map(|k| (k, true)).collect(),
        ..Default::default()
    };
    apply_locked(slug, install, &changes)
}

pub fn failure_reason(error: &str) -> Option<&'static str> {
    let reasons = [
        ("was not installed by Hydra", "reason_not_ours"),
        ("belongs to another installed mod", "reason_other_mod"),
        ("checksum mismatch", "reason_damaged"),
        ("size mismatch", "reason_damaged"),
        ("is too large", "reason_too_large"),
        ("more than one", "reason_variants"),
        ("no mod files", "reason_no_files"),
        ("missing dependency", "reason_dependency"),
        ("unknown dependency", "reason_dependency"),
        (UNREADABLE_STATE, "reason_settings"),
        (UNREADABLE_RECORD, "reason_record"),
    ];
    reasons
        .into_iter()
        .find(|(text, _)| error.contains(text))
        .map(|(_, key)| key)
}

fn install_one(
    client: &Client,
    slug: &str,
    spec: &Spec,
    install: &Path,
    dir: &Path,
    item: &CatalogMod,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<(), String> {
    let (url, file_name) = match (&item.download_url, &item.file_name) {
        (Some(url), name) => (url.clone(), name.clone()),
        _ => {
            let found = details(client, slug, item);
            (found.download_url.ok_or("no download")?, found.file_name)
        }
    };
    let work = std::env::temp_dir()
        .join("hydra-recompilation-mods")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let name = safe_name(&file_name.unwrap_or_else(|| format!("{}.zip", item.name)));
    let file = work.join(&name);
    let downloaded = download(client, &url, &file, progress)
        .and_then(|_| check_sha256(&file, item.sha256.as_deref()))
        .and_then(|_| check_size(&file, item));
    let _guard = lock_mods();
    let ready = check_state(spec, install).and_then(|_| load_installed(slug, install));
    let mut store = match ready {
        Ok(store) => store,
        Err(e) => {
            let _ = fs::remove_dir_all(&work);
            return Err(e);
        }
    };
    let disabled = disabled_keys(slug, install, &item.key);
    let result = downloaded.and_then(|_| {
        place(
            spec,
            &file,
            &work,
            dir,
            item.folder.as_deref().unwrap_or(&item.name),
            &taken_keys(&store, &item.key),
            &owned_keys(&store, &item.key),
        )
    });
    let _ = fs::remove_dir_all(&work);
    let keys = result?;
    let old = store
        .get(&item.key)
        .map(|old| old.keys.clone())
        .unwrap_or_default();
    store.insert(item.key.clone(), unfinished_record(&item.name, &old, &keys));
    save_installed(slug, install, &store)?;
    for key in &keys {
        remove_path(&dir.join(format!("{key}{DISABLED}")))?;
    }
    enable_new(spec, install, dir, &keys)?;
    let off = keys_to_disable(&old, &keys, &disabled);
    if !off.is_empty() {
        let changes = Changes {
            enabled: off.into_iter().map(|k| (k, false)).collect(),
            ..Default::default()
        };
        apply_locked(slug, install, &changes)?;
    }
    for key in old.iter().filter(|k| !keys.contains(k)) {
        remove_path(&dir.join(key))?;
        remove_path(&dir.join(format!("{key}{DISABLED}")))?;
    }
    store.insert(
        item.key.clone(),
        Installed {
            version: item.version.clone(),
            name: item.name.clone(),
            keys,
        },
    );
    save_installed(slug, install, &store)
}

fn unfinished_record(name: &str, old: &[String], new: &[String]) -> Installed {
    let mut keys = new.to_vec();
    keys.extend(old.iter().filter(|k| !new.contains(k)).cloned());
    Installed {
        version: Some(String::new()),
        name: name.to_string(),
        keys,
    }
}

fn keys_to_disable(old: &[String], new: &[String], disabled: &[String]) -> Vec<String> {
    let renamed_off: Vec<&String> = disabled.iter().filter(|k| !new.contains(k)).collect();
    let all_off = !old.is_empty() && old.iter().all(|k| disabled.contains(k));
    let mut off: Vec<String> = new
        .iter()
        .filter(|k| {
            if old.contains(k) {
                disabled.contains(k)
            } else {
                all_off || !renamed_off.is_empty()
            }
        })
        .cloned()
        .collect();
    off.extend(renamed_off.into_iter().cloned());
    off
}

pub fn uninstall(slug: &str, install: &Path, key: &str) -> Result<(), String> {
    let _guard = lock_mods();
    let Some(entry) = load_installed(slug, install)?.get(key).cloned() else {
        return Ok(());
    };
    let changes = Changes {
        removed: entry.keys.clone(),
        ..Default::default()
    };
    apply_locked(slug, install, &changes)?;
    let mut store = load_installed(slug, install)?;
    store.remove(key);
    save_installed(slug, install, &store)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(keys: &[&str]) -> Installed {
        Installed {
            version: None,
            name: String::new(),
            keys: keys.iter().map(|k| k.to_string()).collect(),
        }
    }

    fn names(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| k.to_string()).collect()
    }

    #[test]
    fn an_update_keeps_each_file_on_or_off() {
        let off = |old: &[&str], new: &[&str], disabled: &[&str]| {
            keys_to_disable(&names(old), &names(new), &names(disabled))
        };
        assert_eq!(off(&["a", "b"], &["a", "b"], &["a"]), names(&["a"]));
        assert_eq!(off(&["m-1"], &["m-2"], &["m-1"]), names(&["m-2", "m-1"]));
        assert_eq!(off(&["a", "b"], &["a", "c"], &["a"]), names(&["a"]));
        assert_eq!(off(&["a"], &["a", "b"], &["a"]), names(&["a", "b"]));
        assert!(off(&[], &["a"], &[]).is_empty());
    }

    #[test]
    fn an_oversized_folder_manifest_is_ignored() {
        let dir = std::env::temp_dir().join(format!("hydra-mods-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mod.json");
        fs::write(&path, r#"{"name": "Small"}"#).unwrap();
        assert_eq!(read_manifest(&dir, None).name.as_deref(), Some("Small"));
        let padding = " ".repeat(MANIFEST_MAX_BYTES as usize);
        fs::write(&path, format!(r#"{{"name": "Large"}}{padding}"#)).unwrap();
        assert!(read_manifest(&dir, None).name.is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_broken_settings_file_is_refused_and_left_alone() {
        let dir = std::env::temp_dir().join(format!("hydra-mods-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        assert_eq!(load_json(&path).unwrap(), json!({}));
        fs::write(&path, " \n").unwrap();
        assert_eq!(load_json(&path).unwrap(), json!({}));
        for broken in [&b"{\"volume\": 5,}"[..], b"[1]", b"{\"a\": \"\xff\"}"] {
            fs::write(&path, broken).unwrap();
            assert!(load_json(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), broken);
        }
        fs::write(&path, "\u{feff}{\"volume\": 5}").unwrap();
        let value = load_json(&path).unwrap();
        assert_eq!(value["volume"], 5);
        write_json(&path, &value).unwrap();
        assert!(fs::read_to_string(&path).unwrap().starts_with('\u{feff}'));
        let flags = dir.join("mods.txt");
        fs::write(&flags, b"a=1\n\xff").unwrap();
        let set = BTreeMap::from([("b".to_string(), true)]);
        assert!(write_flags(&flags, None, &set, &BTreeSet::new()).is_err());
        assert_eq!(fs::read(&flags).unwrap(), b"a=1\n\xff");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_broken_port_keeps_its_settings_and_its_record() {
        let install = std::env::temp_dir().join(format!("hydra-mods-{}", uuid::Uuid::new_v4()));
        let slug = "symphonyrecomp";
        let settings = install.join("settings.json");
        let record = store_path(slug, &install);
        fs::create_dir_all(record.parent().unwrap()).unwrap();
        fs::write(&settings, "{\"volume\": 5,}").unwrap();
        assert!(apply(slug, &install, &Changes::default()).is_err());
        assert_eq!(fs::read_to_string(&settings).unwrap(), "{\"volume\": 5,}");
        fs::write(&settings, "{\"volume\": 5}").unwrap();
        apply(slug, &install, &Changes::default()).unwrap();
        fs::write(&record, "{broken").unwrap();
        assert!(uninstall(slug, &install, "a").is_err());
        assert!(apply(slug, &install, &Changes::default()).is_err());
        assert_eq!(fs::read_to_string(&record).unwrap(), "{broken");
        fs::remove_dir_all(&install).unwrap();
    }

    #[test]
    fn a_disabled_mod_is_turned_on_again() {
        let install = std::env::temp_dir().join(format!("hydra-mods-{}", uuid::Uuid::new_v4()));
        let slug = "symphonyrecomp";
        let folder = mods_dir(slug, &install).unwrap().join("dep");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("mod.json"), "{\"id\": \"dep\"}").unwrap();
        let store = BTreeMap::from([("thunderstore:a-dep".to_string(), entry(&["dep"]))]);
        save_installed(slug, &install, &store).unwrap();
        let changes = Changes {
            enabled: BTreeMap::from([("dep".to_string(), false)]),
            ..Default::default()
        };
        apply(slug, &install, &changes).unwrap();
        assert_eq!(
            disabled_keys(slug, &install, "thunderstore:a-dep"),
            names(&["dep"])
        );
        enable_mod(slug, &install, "thunderstore:a-dep").unwrap();
        assert!(disabled_keys(slug, &install, "thunderstore:a-dep").is_empty());
        fs::remove_dir_all(&install).unwrap();
    }

    #[test]
    fn install_errors_have_a_reason() {
        assert_eq!(
            failure_reason("x already exists and was not installed by Hydra"),
            Some("reason_not_ours")
        );
        assert_eq!(failure_reason("checksum mismatch"), Some("reason_damaged"));
        assert_eq!(failure_reason("timed out"), None);
    }

    #[test]
    fn an_unfinished_update_tracks_old_and_new_files() {
        let record = unfinished_record("Mod", &names(&["a", "b"]), &names(&["b", "c"]));
        assert_eq!(record.keys, names(&["b", "c", "a"]));
        assert_eq!(record.version.as_deref(), Some(""));
    }

    #[test]
    fn dependency_needs_the_required_version() {
        let mut store = BTreeMap::new();
        let mut old = entry(&["lib"]);
        old.version = Some("1.2.0".into());
        store.insert("thunderstore:Owner-Lib".to_string(), old);
        let dep = |version: &str| CatalogMod {
            key: "thunderstore:Owner-Lib".into(),
            source: "thunderstore",
            version: Some(version.into()),
            ..Default::default()
        };
        assert!(dependency_met(&dep("1.2.0"), &store));
        assert!(dependency_met(&dep("1.1.9"), &store));
        assert!(dependency_met(&dep("1.2"), &store));
        assert!(!dependency_met(&dep("1.10.0"), &store));
        assert!(!dependency_met(&dep("2.0.0"), &store));
        let missing = CatalogMod {
            key: "thunderstore:Owner-Other".into(),
            ..dep("1.0.0")
        };
        assert!(!dependency_met(&missing, &store));
    }

    #[test]
    fn nested_dependencies_install_first_and_cycles_end() {
        let make = |full: &str, deps: &[&str]| {
            let mut dep = thunderstore_dependency(full).unwrap();
            dep.dependencies = deps.iter().map(|d| d.to_string()).collect();
            dep
        };
        let known: BTreeMap<String, CatalogMod> = [
            make("A-Lib-1.0.0", &["B-Core-1.0.0"]),
            make("B-Core-1.0.0", &["A-Lib-1.0.0", "C-Base-1.0.0"]),
            make("C-Base-1.0.0", &[]),
        ]
        .into_iter()
        .map(|m| {
            (
                format!(
                    "{}-{}",
                    m.key.trim_start_matches("thunderstore:"),
                    m.version.clone().unwrap()
                ),
                m,
            )
        })
        .collect();
        let lookup = |d: &str| Ok(known.get(d).cloned());
        let needs = |_: &CatalogMod| true;
        let expand = |d: CatalogMod| Ok(d);
        let root = make("Z-Mod-1.0.0", &["A-Lib-1.0.0"]);
        let mut visiting = BTreeSet::from([root.key.clone()]);
        let mut out = Vec::new();
        resolve_dependencies(&root, &lookup, &needs, &expand, &mut visiting, &mut out).unwrap();
        let keys: Vec<&str> = out.iter().map(|m| m.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "thunderstore:C-Base",
                "thunderstore:B-Core",
                "thunderstore:A-Lib"
            ]
        );
    }

    #[test]
    fn shared_dependency_keeps_the_highest_required_version() {
        let make = |full: &str, deps: &[&str]| {
            let mut dep = thunderstore_dependency(full).unwrap();
            dep.dependencies = deps.iter().map(|d| d.to_string()).collect();
            dep
        };
        let known: BTreeMap<String, CatalogMod> = [
            make("A-Lib-1.0.0", &["C-Base-1.0.0"]),
            make("B-Core-1.0.0", &["C-Base-2.0.0"]),
            make("C-Base-1.0.0", &[]),
            make("C-Base-2.0.0", &[]),
        ]
        .into_iter()
        .map(|m| {
            let id = format!(
                "{}-{}",
                m.key.trim_start_matches("thunderstore:"),
                m.version.clone().unwrap()
            );
            (id, m)
        })
        .collect();
        let lookup = |d: &str| Ok(known.get(d).cloned());
        let needs = |_: &CatalogMod| true;
        let expand = |d: CatalogMod| Ok(d);
        let root = make("Z-Mod-1.0.0", &["A-Lib-1.0.0", "B-Core-1.0.0"]);
        let mut visiting = BTreeSet::from([root.key.clone()]);
        let mut out = Vec::new();
        resolve_dependencies(&root, &lookup, &needs, &expand, &mut visiting, &mut out).unwrap();
        let bases: Vec<&CatalogMod> = out
            .iter()
            .filter(|m| m.key == "thunderstore:C-Base")
            .collect();
        assert_eq!(bases.len(), 1);
        assert_eq!(bases[0].version.as_deref(), Some("2.0.0"));
    }

    #[test]
    fn failed_placement_restores_what_it_replaced() {
        let root = std::env::temp_dir().join(format!("hydra-mods-test-{}", uuid::Uuid::new_v4()));
        let dir = root.join("mods");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("one.dll"), b"old").unwrap();
        fs::write(root.join("one.dll"), b"new").unwrap();
        let items = vec![
            Placement {
                source: root.join("one.dll"),
                name: "one.dll".into(),
                tree: false,
            },
            Placement {
                source: root.join("missing.dll"),
                name: "two.dll".into(),
                tree: false,
            },
        ];
        let owned: BTreeSet<String> = ["one.dll".to_string()].into();
        let result = apply_placements(&items, &dir, &root, &BTreeSet::new(), &owned);
        assert!(result.is_err());
        assert_eq!(fs::read(dir.join("one.dll")).unwrap(), b"old");
        assert!(!dir.join("two.dll").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn archive_links_are_not_followed() {
        let root = std::env::temp_dir().join(format!("hydra-mods-test-{}", uuid::Uuid::new_v4()));
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        fs::write(out.join("a.txt"), b"a").unwrap();
        std::os::unix::fs::symlink(&out, out.join("loop")).unwrap();
        let mut all = Vec::new();
        walk(&out, &mut all);
        assert_eq!(all, vec![out.join("a.txt")]);
        let to = root.join("copy");
        copy_tree(&out, &to).unwrap();
        assert!(to.join("a.txt").is_file());
        assert!(!to.join("loop").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_destinations_are_rejected() {
        let root = std::env::temp_dir().join(format!("hydra-mods-test-{}", uuid::Uuid::new_v4()));
        let dir = root.join("mods");
        fs::create_dir_all(&dir).unwrap();
        fs::write(root.join("a.o2r"), b"a").unwrap();
        let item = |source: &str| Placement {
            source: root.join(source),
            name: "mod.o2r".into(),
            tree: false,
        };
        let items = vec![item("a.o2r"), item("a.o2r")];
        assert!(apply_placements(&items, &dir, &root, &BTreeSet::new(), &BTreeSet::new()).is_err());
        assert!(!dir.join("mod.o2r").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_dependency_missing_one_file_is_not_complete() {
        let root = std::env::temp_dir().join(format!("hydra-mods-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let both = entry(&["a.dll", "b.dll"]);
        fs::write(root.join("a.dll"), b"x").unwrap();
        assert!(files_present(&both, &root));
        assert!(!files_complete(&both, &root));
        fs::write(root.join("b.dll.disabled"), b"x").unwrap();
        assert!(files_complete(&both, &root));
        assert!(!files_complete(&entry(&[]), &root));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn deleted_dependency_files_are_not_present() {
        let root = std::env::temp_dir().join(format!("hydra-mods-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let entry = entry(&["lib.dll"]);
        assert!(!files_present(&entry, &root));
        fs::write(root.join("lib.dll"), b"x").unwrap();
        assert!(files_present(&entry, &root));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn markdown_links_keep_unrelated_brackets() {
        assert_eq!(markdown_text("see [note] and [x](y)"), "see [note] and x");
        assert_eq!(markdown_text("[a](b) and [c](d)"), "a and c");
    }

    #[test]
    fn gamebanana_picks_the_newest_matching_file() {
        let files = vec![
            json!({"_sFile": "old.o2r", "_tsDateAdded": 1}),
            json!({"_sFile": "new.zip", "_tsDateAdded": 9}),
            json!({"_sFile": "mid.o2r", "_tsDateAdded": 5}),
        ];
        let wanted = vec!["o2r".to_string()];
        assert_eq!(pick_file(&files, &wanted).unwrap()["_sFile"], "mid.o2r");
        assert_eq!(pick_file(&files, &[]).unwrap()["_sFile"], "new.zip");
        assert!(pick_file(&[], &wanted).is_none());
    }

    #[test]
    fn store_moves_into_the_mods_folder() {
        let root = std::env::temp_dir().join(format!("hydra-mods-test-{}", uuid::Uuid::new_v4()));
        let old = root.join(STORE_FILE);
        let new = root.join("mods").join(STORE_FILE);
        fs::create_dir_all(&root).unwrap();
        fs::write(&old, b"{}").unwrap();
        migrate_store(&new, &old);
        assert!(new.is_file());
        assert!(!old.exists());
        fs::write(&old, b"stale").unwrap();
        migrate_store(&new, &old);
        assert_eq!(fs::read(&new).unwrap(), b"{}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn taken_keys_skip_the_mod_being_installed() {
        let mut store = BTreeMap::new();
        store.insert("a".to_string(), entry(&["one", "two"]));
        store.insert("b".to_string(), entry(&["three"]));
        let taken = taken_keys(&store, "a");
        assert!(taken.contains("three"));
        assert!(!taken.contains("one"));
        assert!(claim("one", &taken).is_ok());
        assert!(claim("three", &taken).is_err());
    }

    #[test]
    fn place_refuses_a_file_owned_by_another_mod() {
        let spec: Spec = serde_json::from_value(json!({
            "dir": "mods",
            "kind": "manual",
            "files": ["dll"],
        }))
        .unwrap();
        let root = std::env::temp_dir().join(format!("hydra-mods-test-{}", uuid::Uuid::new_v4()));
        let dir = root.join("mods");
        fs::create_dir_all(&root).unwrap();
        let file = root.join("same.dll");
        fs::write(&file, b"new").unwrap();
        let taken: BTreeSet<String> = ["same.dll".to_string()].into();
        assert!(place(&spec, &file, &root, &dir, "same", &taken, &BTreeSet::new()).is_err());
        assert!(!dir.join("same.dll").exists());
        let kept = place(
            &spec,
            &file,
            &root,
            &dir,
            "same",
            &BTreeSet::new(),
            &BTreeSet::new(),
        )
        .unwrap();
        assert!(
            place(
                &spec,
                &file,
                &root,
                &dir,
                "same",
                &BTreeSet::new(),
                &BTreeSet::new()
            )
            .is_err()
        );
        let owned: BTreeSet<String> = ["same.dll".to_string()].into();
        assert!(place(&spec, &file, &root, &dir, "same", &BTreeSet::new(), &owned).is_ok());
        assert_eq!(kept, vec!["same.dll".to_string()]);
        let _ = fs::remove_dir_all(&root);
    }
}

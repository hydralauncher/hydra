//! PS3 trophies from RPCS3: the TROPUSR.DAT reader, the trophy set ids a
//! game's discs and installed copy list, every RPCS3 user's trophy files,
//! and where a game's trophies are (with the catalogue's icons as the
//! fallback; the unlocks the achievement watcher merges and the files a
//! reset removes).
//!
//! RPCS3 keeps each PS3 user's trophies in
//! `dev_hdd0/home/<8 digits>/trophy/<NP comm id>/TROPUSR.DAT`; the set's
//! id (`NPWR00000_00`) is a folder of the disc's `PS3_GAME/TROPDIR` (or the
//! installed game's `dev_hdd0/game/<title id>/TROPDIR`). The trophy's name
//! in Hydra's catalogue is its id in the set.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use hydra_core::achievement_store::{self, StoredUnlock};
use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use regex::Regex;
use serde_json::Value;

use crate::{cloud_save_rpcs3, config, known, paths, sku};

const TROPUSR_MAGIC: u32 = 0x818f_54ad;
const TROPUSR_HEADER_SIZE: usize = 0x30;
const TROPUSR_TABLE_HEADER_SIZE: usize = 0x20;
const TROPUSR_ENTRY_HEADER_SIZE: usize = 0x10;
const TROPUSR_STATE_TABLE_TYPE: u32 = 6;
const TROPUSR_STATE_ENTRY_MIN_SIZE: usize = 0x20;
const RTC_TICKS_PER_MS: u64 = 1000;
/// Milliseconds from 0001-01-01 (the PS3 RTC's epoch) to 1970-01-01.
const RTC_EPOCH_OFFSET_MS: i128 = 62_135_596_800_000;
const TROPUSR_FILE: &str = "TROPUSR.DAT";

/// How long a game without a trophy catalogue waits before the API is asked
/// again.
pub const CATALOGUE_RETRY_INTERVAL: Duration = Duration::from_secs(30);

/// `NPWR`, five digits, `_` and two digits (any case).
fn np_comm_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^NPWR\d{5}_\d{2}$").expect("np comm id"))
}

/// `/\/(NPWR\d{5}_\d{2})\//i`
fn np_comm_id_segment_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)/(NPWR\d{5}_\d{2})/").expect("np comm id segment"))
}

/// Eight digits.
fn is_user_id(name: &str) -> bool {
    name.len() == 8 && name.bytes().all(|b| b.is_ascii_digit())
}

fn be32(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(data[at..at + 4].try_into().unwrap_or_default())
}

fn be64(data: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(data[at..at + 8].try_into().unwrap_or_default())
}

/// Microseconds since 0001-01-01, `None` before 1970.
fn rtc_tick_to_unix_ms(tick: u64) -> Option<i64> {
    let unix_ms = (tick / RTC_TICKS_PER_MS) as i128 - RTC_EPOCH_OFFSET_MS;
    (unix_ms > 0).then_some(unix_ms as i64)
}

/// The unlocked trophies of the state table (type 6), each at its unlock time
/// (`fallback_unlock_time` when it has none). `None` when the file isn't a
/// whole TROPUSR.DAT.
pub fn parse_tropusr(data: &[u8], fallback_unlock_time: i64) -> Option<Vec<StoredUnlock>> {
    if data.len() < TROPUSR_HEADER_SIZE || be32(data, 0) != TROPUSR_MAGIC {
        return None;
    }
    let table_count = be32(data, 8) as usize;
    let tables_end =
        TROPUSR_HEADER_SIZE as u128 + table_count as u128 * TROPUSR_TABLE_HEADER_SIZE as u128;
    if (data.len() as u128) < tables_end {
        return None;
    }
    for table in 0..table_count {
        let header = TROPUSR_HEADER_SIZE + table * TROPUSR_TABLE_HEADER_SIZE;
        if be32(data, header) != TROPUSR_STATE_TABLE_TYPE {
            continue;
        }
        let entry_size = be32(data, header + 4) as usize;
        let entry_count = be32(data, header + 12) as usize;
        let offset = be64(data, header + 16);
        let stride = TROPUSR_ENTRY_HEADER_SIZE + entry_size;
        if entry_size < TROPUSR_STATE_ENTRY_MIN_SIZE {
            return None;
        }
        if offset as u128 + entry_count as u128 * stride as u128 > data.len() as u128 {
            return None;
        }
        let offset = offset as usize;
        let mut unlocked = Vec::new();
        for entry in 0..entry_count {
            let contents = offset + entry * stride + TROPUSR_ENTRY_HEADER_SIZE;
            if be32(data, contents + 4) == 0 {
                continue;
            }
            unlocked.push(StoredUnlock::new(
                be32(data, contents).to_string(),
                rtc_tick_to_unix_ms(be64(data, contents + 16)).unwrap_or(fallback_unlock_time),
            ));
        }
        return Some(unlocked);
    }
    None
}

/// The configured RPCS3's `dev_hdd0/home`, else (no folder picked) every
/// valid config folder's.
pub fn home_roots(executable: Option<&str>, selected_root: Option<&str>) -> Vec<PathBuf> {
    let roots = paths::rpcs3_config_roots(executable);
    let (_, location) = cloud_save_rpcs3::config_root_status(executable, selected_root, &roots);
    if let Some(location) = location {
        return vec![location.home_root];
    }
    if selected_root.is_some_and(|r| !r.is_empty()) {
        return Vec::new();
    }
    let mut homes: Vec<PathBuf> = Vec::new();
    for root in &roots {
        if let Some(location) = cloud_save_rpcs3::validate_config_root(root)
            && !homes.contains(&location.home_root)
        {
            homes.push(location.home_root);
        }
    }
    homes
}

/// The folders in `directory` (links aren't followed).
fn directory_names(directory: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// An ISO's `PS3_GAME/TROPDIR`, a folder's `PS3_GAME/TROPDIR` or `TROPDIR`, a
/// file's (EBOOT.BIN) `../../TROPDIR`.
fn disc_trophy_dir_names(disc_path: &str) -> Vec<String> {
    let path = Path::new(disc_path);
    let Ok(meta) = fs::metadata(path) else {
        return Vec::new();
    };
    if meta.is_file() && disc_path.to_lowercase().ends_with(".iso") {
        return sku::iso_ps3_trophy_dir_names(path);
    }
    let candidates = if meta.is_dir() {
        vec![path.join("PS3_GAME").join("TROPDIR"), path.join("TROPDIR")]
    } else {
        let up = path
            .parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new(""));
        vec![up.join("TROPDIR")]
    };
    candidates.iter().flat_map(|c| directory_names(c)).collect()
}

/// The ids once each, uppercased, in the order they were found.
fn unique_upper(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let upper = name.to_uppercase();
        if !out.contains(&upper) {
            out.push(upper);
        }
    }
    out
}

/// The trophy sets the discs and the installed copy
/// (`<dev_hdd0>/game/<title id>/TROPDIR`) list.
pub fn resolve_np_comm_ids(
    game: &Value,
    disc_paths: &[String],
    home_roots: &[PathBuf],
) -> Vec<String> {
    let title_ids = hydra_cloud_save::rpcs3::title_ids_for_game(game);
    let installed = home_roots.iter().flat_map(|home| {
        let hdd0 = home.parent().unwrap_or(Path::new("")).to_path_buf();
        title_ids
            .iter()
            .map(move |id| hdd0.join("game").join(id).join("TROPDIR"))
    });
    let names = disc_paths
        .iter()
        .flat_map(|disc| disc_trophy_dir_names(disc))
        .chain(installed.flat_map(|dir| directory_names(&dir)))
        .filter(|name| np_comm_id_re().is_match(name));
    unique_upper(names)
}

/// The set ids in the catalogue's icon URLs (`.../NPWR00160_00/0.webp`).
pub fn np_comm_ids_from_icons(definitions: &[Value]) -> Vec<String> {
    let ids = definitions.iter().flat_map(|definition| {
        ["icon", "icongray"].into_iter().filter_map(|key| {
            let url = definition.get(key).and_then(Value::as_str)?;
            np_comm_id_segment_re()
                .captures(url)
                .map(|c| c[1].to_string())
        })
    });
    unique_upper(ids)
}

/// Every RPCS3 user's TROPUSR.DAT of these sets, sorted.
pub fn list_tropusr_files(home_roots: &[PathBuf], np_comm_ids: &[String]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = home_roots
        .iter()
        .flat_map(|home| {
            directory_names(home)
                .into_iter()
                .filter(|user| is_user_id(user))
                .flat_map(move |user| {
                    np_comm_ids
                        .iter()
                        .map(move |id| home.join(&user).join("trophy").join(id).join(TROPUSR_FILE))
                })
        })
        .filter(|file| fs::metadata(file).is_ok_and(|m| m.is_file()))
        .collect();
    files.sort_by_key(|f| f.to_string_lossy().into_owned());
    files
}

fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

/// The unlocks of every file, the earliest time per trophy. `None` when one
/// of them can't be read whole.
pub fn read_unlocked_trophies(files: &[PathBuf]) -> Option<Vec<StoredUnlock>> {
    let mut lists = Vec::new();
    for file in files {
        let data = fs::read(file).ok();
        let meta = fs::metadata(file).ok();
        let (Some(data), Some(meta)) = (data, meta) else {
            return None;
        };
        lists.push(parse_tropusr(&data, mtime_ms(&meta))?);
    }
    let mut earliest: Vec<StoredUnlock> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for trophy in lists.into_iter().flatten() {
        match index.get(&trophy.name) {
            Some(&at) => {
                if trophy.unlock_time < earliest[at].unlock_time {
                    earliest[at] = trophy;
                }
            }
            None => {
                index.insert(trophy.name.clone(), earliest.len());
                earliest.push(trophy);
            }
        }
    }
    Some(earliest)
}

// ---- where a game's trophies are

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sources {
    pub home_roots: Vec<PathBuf>,
    pub np_comm_ids: Vec<String>,
}

/// The session's disc, the selected one, every disc.
fn game_disc_paths(game: &Value, disc_path: Option<&str>) -> Vec<String> {
    let discs = game
        .get("discs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| d.get("path").and_then(Value::as_str));
    let mut out: Vec<String> = Vec::new();
    for path in disc_path
        .into_iter()
        .chain(game.get("selectedDiscPath").and_then(Value::as_str))
        .chain(discs)
        .filter(|p| !p.is_empty())
    {
        if !out.iter().any(|p| p == path) {
            out.push(path.to_string());
        }
    }
    out
}

fn text<'a>(game: &'a Value, key: &str) -> &'a str {
    game.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn next_catalogue_fetch() -> &'static Mutex<HashMap<String, Instant>> {
    static NEXT: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    NEXT.get_or_init(Default::default)
}

/// The set ids in the catalogue's icons (the memory's, else the API's at most
/// every 30s per game).
fn catalogue_np_comm_ids(api: Option<&HydraApi>, db: &Db, game: &Value) -> Vec<String> {
    let (shop, object_id) = (text(game, "shop"), text(game, "objectId"));
    let memory = achievement_store::memory();
    if let Some(cached) = memory
        .get(shop, object_id)
        .filter(|c| !c.definitions.is_empty())
    {
        return np_comm_ids_from_icons(&cached.definitions);
    }
    let Some(api) = api else {
        return Vec::new();
    };
    let key = keys::game(shop, object_id);
    let waiting = next_catalogue_fetch()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .is_some_and(|at| Instant::now() < *at);
    if waiting {
        return Vec::new();
    }
    let catalogue =
        achievement_store::game_achievement_data(api, db, memory, shop, object_id, false)
            .unwrap_or_default();
    let mut next = next_catalogue_fetch()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if catalogue.is_empty() {
        next.insert(key, Instant::now() + CATALOGUE_RETRY_INTERVAL);
    } else {
        next.remove(&key);
    }
    drop(next);
    np_comm_ids_from_icons(&catalogue)
}

/// The RPCS3 home folders and the game's trophy sets (its discs', else the
/// catalogue's).
pub fn resolve_sources(
    db: &Db,
    api: Option<&HydraApi>,
    game: &Value,
    disc_path: Option<&str>,
) -> Option<Sources> {
    let config = config::get_emulator_config(db, "ps3");
    let selected = config.rpcs3_config_root.clone().flatten();
    let home_roots = home_roots(config.executable(), selected.as_deref());
    if home_roots.is_empty() {
        return None;
    }
    let disc_ids = resolve_np_comm_ids(game, &game_disc_paths(game, disc_path), &home_roots);
    let np_comm_ids = if disc_ids.is_empty() {
        catalogue_np_comm_ids(api, db, game)
    } else {
        disc_ids
    };
    (!np_comm_ids.is_empty()).then_some(Sources {
        home_roots,
        np_comm_ids,
    })
}

/// A PS3 game's trophy files.
fn game_tropusr_files(db: &Db, api: Option<&HydraApi>, game: &Value) -> Vec<PathBuf> {
    if known::platform_to_system(game.get("platform").and_then(Value::as_str)) != Some("ps3") {
        return Vec::new();
    }
    match resolve_sources(db, api, game, None) {
        Some(sources) => list_tropusr_files(&sources.home_roots, &sources.np_comm_ids),
        None => Vec::new(),
    }
}

/// What the game's trophy files have unlocked (the achievement watcher's
/// first sync and pre-search). Blocking.
pub fn read_unlocks(db: &Db, api: Option<&HydraApi>, game: &Value) -> Vec<StoredUnlock> {
    let files = game_tropusr_files(db, api, game);
    if files.is_empty() {
        return Vec::new();
    }
    read_unlocked_trophies(&files).unwrap_or_default()
}

/// An achievements reset deletes the game's TROPUSR.DAT files (`rm --force`:
/// a file already gone is fine). Every user's file is tried, then the first
/// failure is reported. Blocking.
pub fn remove_files(db: &Db, api: Option<&HydraApi>, game: &Value) -> std::io::Result<()> {
    let mut failure = None;
    for file in game_tropusr_files(db, api, game) {
        log::info!(target: "achievements", "deleting {}", file.display());
        match fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                failure.get_or_insert(error);
            }
            _ => {}
        }
    }
    failure.map_or(Ok(()), Err)
}

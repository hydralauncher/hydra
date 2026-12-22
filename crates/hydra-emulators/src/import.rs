//! The ROM import: scan an emulator's ROM folders, read each disc's serial,
//! match the serials against the LaunchBox catalogue and add the matches to
//! the library with their discs.
//!
//! For PS3, RPCS3's games.yml is the first serial source and the serials read
//! from discs are merge-written back (`rom_paths`).
//!
//! Every game written runs the app's first achievement sync
//! (`set_on_game_persisted`), and the profile batch is followed by a merge
//! of the imported games' profile entries
//! (`hydra_core::library_sync::merge_imported_profile_game`).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_core::library_actions;
use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::config::{self, RomFolder};
use crate::{known, launch, scan, sku};

const SHOP_DETAILS_CHUNK: usize = 100;
const SHOP_DETAILS_TIMEOUT: Duration = Duration::from_secs(30);
const SHOP_DETAILS_ATTEMPTS: usize = 3;
const PROFILE_BATCH_CHUNK: usize = 100;
/// Profile requests at a time in the merge after the profile batch.
const TARGETED_MERGE_CONCURRENCY: usize = 10;

type GameHook = Box<dyn Fn(&str, &str) + Send + Sync>;
static ON_PERSISTED: OnceLock<GameHook> = OnceLock::new();

/// The first achievement sync after each imported game is written (`shop`,
/// `objectId`); the app runs it off the import's thread.
pub fn set_on_game_persisted(hook: GameHook) {
    let _ = ON_PERSISTED.set(hook);
}
const SCAN_BAND: f64 = 15.0;
const EXTRACT_BAND: f64 = 70.0;

#[derive(Clone, Debug, PartialEq)]
pub struct FolderInput {
    pub path: String,
    pub scan_subfolders: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// "scanning" or "matching"
    pub phase: &'static str,
    pub processed: usize,
    pub total: usize,
    pub percent: f64,
    pub current_file: Option<String>,
    /// "matched", "wrong_platform" or "unmatched"
    pub status: Option<&'static str>,
    pub discovered: usize,
    pub matched: usize,
    pub size_bytes: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnmatchedFile {
    pub name: String,
    pub reason: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportResult {
    pub file_count: f64,
    pub size_bytes: f64,
    pub matched: usize,
    pub unmatched: usize,
    /// The unmatched files, then each skipped PKG ("unsupported_package").
    pub unmatched_files: Vec<UnmatchedFile>,
    /// How many PS4 PKG files the scan left out.
    pub unsupported_packages: usize,
    pub cancelled: bool,
}

fn band_percent(start: f64, width: f64, processed: usize, total: usize) -> f64 {
    if total == 0 {
        return start + width;
    }
    let ratio = (processed as f64 / total as f64).clamp(0.0, 1.0);
    ((start + width * ratio) * 10.0).round() / 10.0
}

fn base_name_without_ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// The number after "disc", "cd" or "disk" (any case, as whole words).
fn parse_disc_number(name: &str) -> Option<u32> {
    let lower = name.to_lowercase();
    let bytes = lower.as_bytes();
    for word in ["disc", "disk", "cd"] {
        let mut start = 0;
        while let Some(found) = lower[start..].find(word) {
            let at = start + found;
            start = at + 1;
            if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
                continue;
            }
            let mut i = at + word.len();
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let digits_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i == digits_start {
                continue;
            }
            if i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                continue;
            }
            if let Ok(n) = lower[digits_start..i].parse() {
                return Some(n);
            }
        }
    }
    None
}

/// Multi-disc siblings collapse to the same key.
pub fn strip_disc_marker(file_name: &str) -> String {
    let base = base_name_without_ext(file_name);
    let mut out = String::new();
    let chars: Vec<char> = base.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // " (Disc 1)", " [CD 2 of 3]"
        if matches!(chars[i], '(' | '[') {
            let close = if chars[i] == '(' { ')' } else { ']' };
            if let Some(end) = chars[i..].iter().position(|c| *c == close) {
                let inner: String = chars[i + 1..i + end].iter().collect();
                if !inner.contains(['(', ')', ']']) && parse_disc_number(&inner).is_some() {
                    while out.ends_with(char::is_whitespace) {
                        out.pop();
                    }
                    i += end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    // " - Disc 1" and " Disc 1"
    let mut text = out;
    loop {
        let lower = text.to_lowercase();
        let Some((at, len)) = ["disc", "disk", "cd"].iter().find_map(|w| {
            let mut start = 0;
            while let Some(f) = lower[start..].find(w) {
                let at = start + f;
                start = at + 1;
                let before_ok = at > 0 && lower.as_bytes()[at - 1].is_ascii_whitespace();
                if !before_ok {
                    continue;
                }
                let rest = &lower[at + w.len()..];
                let trimmed = rest.trim_start();
                let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
                if digits.is_empty() {
                    continue;
                }
                let after = &trimmed[digits.len()..];
                if after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                    continue;
                }
                let end = at + w.len() + (rest.len() - trimmed.len()) + digits.len();
                return Some((at, end - at));
            }
            None
        }) else {
            break;
        };
        let mut cut = at;
        let head = text[..cut].trim_end();
        let head = head.strip_suffix('-').map(str::trim_end).unwrap_or(head);
        cut = head.len();
        text = format!("{}{}", &text[..cut], &text[at + len..]);
    }
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn build_disc_list(files: &[(String, String, Option<String>)]) -> Vec<Value> {
    let mut sorted = files.to_vec();
    sorted.sort_by(
        |a, b| match (parse_disc_number(&a.1), parse_disc_number(&b.1)) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => a.1.to_lowercase().cmp(&b.1.to_lowercase()),
        },
    );
    let many = sorted.len() > 1;
    sorted
        .iter()
        .enumerate()
        .map(|(index, (path, name, sku))| {
            let detected = parse_disc_number(name);
            let number = detected.unwrap_or(index as u32 + 1);
            let label = if detected.is_some() || many {
                format!("Disc {number}")
            } else {
                base_name_without_ext(name).to_string()
            };
            json!({ "path": path, "label": label, "fileName": name, "sku": sku })
        })
        .collect()
}

fn default_platform(system: &str) -> Option<&'static str> {
    match system {
        "ps1" => Some("PlayStation"),
        "ps2" => Some("PlayStation 2"),
        "ps3" => Some("PlayStation 3"),
        "ps4" => Some("PlayStation 4"),
        "psp" => Some("PlayStation Portable"),
        _ => None,
    }
}

fn catalogue_platforms(system: &str) -> &'static [&'static str] {
    match system {
        "ps1" => &["Sony Playstation"],
        "ps2" => &["Sony Playstation 2"],
        "ps3" => &["Sony Playstation 3"],
        "ps4" => &["Sony Playstation 4"],
        "psp" => &["Sony PSP"],
        _ => &["Nintendo GameCube", "Nintendo Wii"],
    }
}

fn normalize_platform(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn entry_platform(entry: &Value) -> Option<&str> {
    entry
        .get("platform")
        .and_then(Value::as_str)
        .or_else(|| entry.pointer("/data/platform").and_then(Value::as_str))
}

fn entry_matches_platform(entry: &Value, system: &str) -> bool {
    let raw = entry_platform(entry).unwrap_or_default();
    if raw.is_empty() {
        return true;
    }
    let normalized = normalize_platform(raw);
    catalogue_platforms(system)
        .iter()
        .any(|p| normalize_platform(p) == normalized)
}

/// POST /games/shop-details in chunks of 100, keyed by the normalized
/// matched SKU.
pub fn fetch_shop_details_for_skus(
    api: &HydraApi,
    skus: &[String],
    language: &str,
    signal: Option<&AtomicBool>,
) -> HashMap<String, Value> {
    let mut lookup = HashMap::new();
    for chunk in skus.chunks(SHOP_DETAILS_CHUNK) {
        if signal.is_some_and(|s| s.load(Ordering::Relaxed)) {
            break;
        }
        // no language: the body has no `language`
        let mut body = json!({ "shop": "launchbox", "skus": chunk });
        if !language.is_empty() {
            body["language"] = json!(language);
        }
        let options = Options {
            needs_auth: false,
            timeout: Some(SHOP_DETAILS_TIMEOUT),
        };
        let mut result = api.post("/games/shop-details", &body, options);
        for _ in 1..SHOP_DETAILS_ATTEMPTS {
            if !matches!(result, Err(ApiError::Network(_)))
                || signal.is_some_and(|s| s.load(Ordering::Relaxed))
            {
                break;
            }
            result = api.post("/games/shop-details", &body, options);
        }
        match result {
            Ok(Value::Array(entries)) => {
                for entry in entries {
                    if entry.get("objectId").and_then(Value::as_str).is_none()
                        || entry.get("data").is_none_or(Value::is_null)
                    {
                        continue;
                    }
                    let matched = entry
                        .get("skus")
                        .or_else(|| entry.get("matchedSkus"))
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    for sku in matched.iter().filter_map(Value::as_str) {
                        lookup.insert(sku::lookup_key(sku), entry.clone());
                    }
                }
            }
            Ok(_) => {}
            Err(e) => {
                log::error!(target: "network", "Failed to fetch launchbox shop-details batch: {e}")
            }
        }
    }
    lookup
}

fn shop_details(object_id: &str, entry: &Value, language: &str) -> Value {
    let data = entry.get("data").cloned().unwrap_or(Value::Null);
    let text = |k: &str| {
        data.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let list = |k: &str| {
        data.get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let description = text("description");
    json!({
        "objectId": object_id,
        "descriptionLanguage": language,
        "name": text("title"),
        "platform": entry_platform(entry),
        "skus": entry.get("skus"),
        "steam_appid": 0,
        "detailed_description": description,
        "about_the_game": description,
        "short_description": "",
        "developers": list("developers"),
        "publishers": list("publishers"),
        "genres": list("genres").iter().enumerate().map(|(i, name)| json!({ "id": i.to_string(), "name": name })).collect::<Vec<_>>(),
        "supported_languages": "",
        "screenshots": list("screenshots").iter().enumerate().map(|(i, url)| json!({ "id": i, "path_thumbnail": url, "path_full": url })).collect::<Vec<_>>(),
        "pc_requirements": { "minimum": "", "recommended": "" },
        "mac_requirements": { "minimum": "", "recommended": "" },
        "linux_requirements": { "minimum": "", "recommended": "" },
        "release_date": { "coming_soon": false, "date": text("releaseDate") },
        "content_descriptors": { "ids": [] },
    })
}

/// The shop cache, the assets and the library entry.
pub fn persist_entry(
    db: &Db,
    entry: &Value,
    language: &str,
    discs: Vec<Value>,
    default_platform: Option<&str>,
    rom_size: Option<f64>,
) {
    let Some(object_id) = entry.get("objectId").and_then(Value::as_str) else {
        return;
    };
    let key = keys::game("launchbox", object_id);
    let _ = db.put_in(
        keys::GAME_SHOP_CACHE,
        &keys::game_shop_cache_item("launchbox", object_id, language),
        &shop_details(object_id, entry, language),
    );
    let assets = entry
        .pointer("/data/assets")
        .cloned()
        .unwrap_or(Value::Null);
    let fallback_title = entry
        .pointer("/data/title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let asset = |k: &str| {
        assets
            .get(k)
            .cloned()
            .filter(|v| !v.is_null())
            .unwrap_or(Value::Null)
    };
    let title = assets
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(fallback_title)
        .to_string();
    let _ = db.put_in(
        keys::GAME_SHOP_ASSETS,
        &key,
        &json!({
            "objectId": object_id,
            "shop": "launchbox",
            "title": title,
            "iconUrl": asset("iconUrl"),
            "libraryHeroImageUrl": asset("libraryHeroImageUrl"),
            "libraryImageUrl": asset("libraryImageUrl"),
            "logoImageUrl": asset("logoImageUrl"),
            "logoPosition": null,
            "coverImageUrl": null,
            "downloadSources": [],
            "updatedAt": config::now_ms(),
        }),
    );
    let platform = entry_platform(entry)
        .or(default_platform)
        .map(str::to_string);
    let existing: Option<Value> = db.get_in(keys::GAMES, &key);
    if let Some(Value::Object(mut game)) = existing {
        // a finished download of the game is cleared
        if let Some(download) = db.get_in::<Value>(keys::DOWNLOADS, &key)
            && download.get("status").and_then(Value::as_str) == Some("complete")
        {
            let _ = db.delete_in(keys::DOWNLOADS, &key);
        }
        game.insert("isDeleted".into(), json!(false));
        if game.get("addedToLibraryAt").is_none_or(Value::is_null) {
            game.insert("addedToLibraryAt".into(), json!(library_actions::now_iso()));
        }
        if let Some(platform) = &platform
            && game
                .get("platform")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
        {
            game.insert("platform".into(), json!(platform));
        }
        let merged = launch::merge_scanned_discs(discs, game.get("discs"));
        let selected = game
            .get("selectedDiscPath")
            .and_then(Value::as_str)
            .map(str::to_string);
        let has_selected = selected.as_deref().is_some_and(|s| {
            merged
                .iter()
                .any(|d| d.get("path").and_then(Value::as_str) == Some(s))
        });
        if !has_selected {
            game.insert(
                "selectedDiscPath".into(),
                merged
                    .first()
                    .and_then(|d| d.get("path"))
                    .cloned()
                    .unwrap_or(Value::Null),
            );
        }
        game.insert("discs".into(), Value::Array(merged));
        let previous = game.get("romSizeBytes").cloned().unwrap_or(Value::Null);
        game.insert(
            "romSizeBytes".into(),
            rom_size.map_or(previous, |s| json!(s)),
        );
        let _ = db.put_in(keys::GAMES, &key, &game);
    } else {
        let selected = discs
            .first()
            .and_then(|d| d.get("path"))
            .cloned()
            .unwrap_or(Value::Null);
        let _ = db.put_in(
            keys::GAMES,
            &key,
            &json!({
                "title": entry.pointer("/data/title").and_then(Value::as_str).unwrap_or(&title),
                "iconUrl": asset("iconUrl"),
                "libraryHeroImageUrl": asset("libraryHeroImageUrl"),
                "logoImageUrl": asset("logoImageUrl"),
                "objectId": object_id,
                "shop": "launchbox",
                "remoteId": null,
                "isDeleted": false,
                "playTimeInMilliseconds": 0,
                "lastTimePlayed": null,
                "addedToLibraryAt": library_actions::now_iso(),
                "platform": platform,
                "discs": discs,
                "selectedDiscPath": selected,
                "romSizeBytes": rom_size,
            }),
        );
    }
    if let Some(hook) = ON_PERSISTED.get() {
        hook("launchbox", object_id);
    }
}

/// POST /profile/games/batch, then the targeted merge of the synced games'
/// profile entries.
pub fn sync_profile_batch(
    db: &Db,
    api: &HydraApi,
    object_ids: &[String],
    signal: Option<&AtomicBool>,
) {
    if object_ids.is_empty() || !api.is_logged_in() {
        return;
    }
    if crate::dry_run() {
        // the merge after it only reads: it still runs, for the games the
        // profile already has
        eprintln!("[dry-run] POST /profile/games/batch {object_ids:?}");
        merge_imported_profile_games(db, api, object_ids);
        return;
    }
    let mut synced: Vec<String> = Vec::new();
    for chunk in object_ids.chunks(PROFILE_BATCH_CHUNK) {
        if signal.is_some_and(|s| s.load(Ordering::Relaxed)) {
            break;
        }
        let payload: Vec<Value> = chunk
            .iter()
            .map(|id| json!({ "objectId": id, "shop": "launchbox", "playTimeInMilliseconds": 0, "lastTimePlayed": null }))
            .collect();
        match api.post(
            "/profile/games/batch",
            &Value::Array(payload),
            Options::default(),
        ) {
            Ok(_) => synced.extend(chunk.iter().cloned()),
            Err(e) => log::error!("Failed to batch-sync launchbox games to profile: {e}"),
        }
    }
    merge_imported_profile_games(db, api, &synced);
}

/// The profile's own fields for the games the import touched, ten requests
/// at a time, merged into the games still in the library. Each chunk's
/// merges are read and written in one batch inside the library write
/// queue, and a collection order saved after the merge began keeps its
/// local positions.
fn merge_imported_profile_games(db: &Db, api: &HydraApi, object_ids: &[String]) {
    let collection_order_revision = hydra_core::library_actions::collection_order_revision(None);
    let unique: Vec<&String> = {
        let mut seen = HashSet::new();
        object_ids
            .iter()
            .filter(|id| seen.insert(id.as_str()))
            .collect()
    };
    for chunk in unique.chunks(TARGETED_MERGE_CONCURRENCY) {
        let remotes: Vec<Option<Map<String, Value>>> = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|object_id| scope.spawn(move || fetch_profile_game(api, object_id)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().ok().flatten())
                .collect()
        });
        let fetched: Vec<Map<String, Value>> = remotes.into_iter().flatten().collect();
        if fetched.is_empty() {
            continue;
        }
        hydra_core::library_actions::with_write_lock(|| {
            let mut batch = hydra_db::Batch::default();
            for remote in &fetched {
                let Some(object_id) = remote.get("objectId").and_then(Value::as_str) else {
                    continue;
                };
                let key = keys::game("launchbox", object_id);
                let Some(Value::Object(local)) = db.get_in::<Value>(keys::GAMES, &key) else {
                    continue;
                };
                let merged = hydra_core::library_sync::merge_imported_profile_game(
                    &local,
                    remote,
                    Some(collection_order_revision),
                );
                let _ = batch.put_in(keys::GAMES, &key, &Value::Object(merged));
            }
            let _ = db.write(batch);
        });
    }
}

/// `GET /profile/games/launchbox/{objectId}`, kept only when it answers for
/// that game.
fn fetch_profile_game(api: &HydraApi, object_id: &str) -> Option<Map<String, Value>> {
    let path = format!(
        "/profile/games/launchbox/{}",
        hydra_core::library_sync::encode_component(object_id)
    );
    let Value::Object(remote) = api.get(&path, &[], Options::default()).ok()? else {
        return None;
    };
    (remote.get("shop").and_then(Value::as_str) == Some("launchbox")
        && remote.get("objectId").and_then(Value::as_str) == Some(object_id))
    .then_some(remote)
}

/// Adds a folder that isn't known yet, keeping a known folder's counts.
pub fn ensure_rom_folder_registered(db: &Db, system: &str, path: &str, scan_subfolders: bool) {
    config::update_emulator_config(db, system, |mut current| {
        if current.rom_folders.iter().any(|f| f.path == path) {
            return current;
        }
        current.rom_folders.push(RomFolder {
            id: uuid::Uuid::new_v4().to_string(),
            path: path.to_string(),
            scan_subfolders,
            file_count: 0.0,
            size_bytes: 0.0,
            last_scan_at: None,
        });
        config::recompute_totals(current)
    });
}

fn persist_rom_folder(
    db: &Db,
    system: &str,
    input: &FolderInput,
    file_count: f64,
    size_bytes: f64,
) {
    config::update_emulator_config(db, system, |mut current| {
        let updated = RomFolder {
            id: current
                .rom_folders
                .iter()
                .find(|f| f.path == input.path)
                .map(|f| f.id.clone())
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            path: input.path.clone(),
            scan_subfolders: input.scan_subfolders,
            file_count,
            size_bytes,
            last_scan_at: Some(config::now_ms()),
        };
        match current
            .rom_folders
            .iter_mut()
            .find(|f| f.path == input.path)
        {
            Some(folder) => *folder = updated,
            None => current.rom_folders.push(updated),
        }
        config::recompute_totals(current)
    });
}

/// `child` is `parent` or inside it.
pub fn is_within(child: &str, parent: &str) -> bool {
    let normalize = |p: &str| {
        let p = p.replace('\\', "/");
        let p = p.trim_end_matches('/').to_string();
        if cfg!(windows) { p.to_lowercase() } else { p }
    };
    let (child, parent) = (normalize(child), normalize(parent));
    child == parent || child.starts_with(&format!("{parent}/"))
}

/// Games of this system inside the scanned folders whose discs are all
/// gone are marked deleted.
fn reconcile_deleted_games(db: &Db, system: &str, folders: &[FolderInput], signal: &AtomicBool) {
    let Ok(games) = db.entries::<Value>(keys::GAMES) else {
        return;
    };
    for (key, mut game) in games {
        if signal.load(Ordering::Relaxed) {
            break;
        }
        let Some(obj) = game.as_object_mut() else {
            continue;
        };
        if obj.get("isDeleted").and_then(Value::as_bool) == Some(true)
            || obj.get("shop").and_then(Value::as_str) != Some("launchbox")
            || known::platform_to_system(obj.get("platform").and_then(Value::as_str))
                != Some(system)
        {
            continue;
        }
        let paths: Vec<String> = obj
            .get("discs")
            .and_then(Value::as_array)
            .map(|d| {
                d.iter()
                    .filter_map(|d| d.get("path").and_then(Value::as_str).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if !paths
            .iter()
            .any(|p| folders.iter().any(|f| is_within(p, &f.path)))
        {
            continue;
        }
        if paths.iter().any(|p| Path::new(p).exists()) {
            continue;
        }
        obj.insert("isDeleted".into(), json!(true));
        let _ = db.put_in(keys::GAMES, &key, &game);
    }
}

struct Scanned {
    folder: String,
    game: scan::ScannedGame,
}

pub fn run_launchbox_import(
    db: &Db,
    api: &HydraApi,
    system: &str,
    folders: &[FolderInput],
    language: &str,
    signal: &AtomicBool,
    mut on_progress: impl FnMut(Progress),
) -> ImportResult {
    let is_cancelled = || signal.load(Ordering::Relaxed);
    // a cancelled import's result: without the skipped PKGs
    let cancelled = |result: ImportResult| ImportResult {
        cancelled: true,
        unsupported_packages: 0,
        unmatched_files: result
            .unmatched_files
            .into_iter()
            .filter(|f| {
                !matches!(
                    f.reason,
                    "unsupported_package" | "update_package" | "dlc_package"
                )
            })
            .collect(),
        ..result
    };
    for folder in folders {
        if is_cancelled() {
            return cancelled(ImportResult::default());
        }
        ensure_rom_folder_registered(db, system, &folder.path, folder.scan_subfolders);
    }
    let Some(binary) = known::known_binary(system) else {
        return ImportResult::default();
    };

    // scan the folders
    let many = folders.len() > 1;
    let mut folder_totals = Vec::new();
    let mut scan_total = 0;
    if many {
        for folder in folders {
            if is_cancelled() {
                break;
            }
            let count = scan::count_rom_groups(
                Path::new(&folder.path),
                binary,
                folder.scan_subfolders,
                Some(signal),
            );
            folder_totals.push(count);
            scan_total += count;
        }
    }
    let mut collected: Vec<Scanned> = Vec::new();
    let mut unsupported_packages: Vec<crate::scan::SkippedPackage> = Vec::new();
    let mut scan_base = 0;
    let mut kept_total = 0;
    for (index, folder) in folders.iter().enumerate() {
        if is_cancelled() {
            break;
        }
        let partial = scan::scan_rom_folder(
            Path::new(&folder.path),
            binary,
            folder.scan_subfolders,
            Some(signal),
            |p| {
                let total = if many { scan_total } else { p.total };
                on_progress(Progress {
                    phase: "scanning",
                    processed: scan_base + p.processed,
                    total,
                    percent: band_percent(0.0, SCAN_BAND, scan_base + p.processed, total),
                    current_file: p.current_file,
                    status: None,
                    discovered: kept_total + p.kept,
                    matched: 0,
                    size_bytes: 0.0,
                })
            },
        );
        scan_base += folder_totals
            .get(index)
            .copied()
            .unwrap_or(partial.games.len());
        kept_total += partial.games.len();
        unsupported_packages.extend(partial.unsupported_packages);
        collected.extend(partial.games.into_iter().map(|game| Scanned {
            folder: folder.path.clone(),
            game,
        }));
    }
    if is_cancelled() {
        return cancelled(ImportResult::default());
    }
    let total_games = collected.len();

    // the serials: RPCS3's games.yml first for PS3 (its title ids by path),
    // then the disc; the ids read from discs go back into games.yml after.
    let ps3_exe = (system == "ps3")
        .then(|| config::get_emulator_config(db, "ps3").executable_path)
        .flatten();
    let ps3_index = (system == "ps3").then(|| {
        crate::rom_paths::path_to_title_id_index(&crate::rom_paths::read_games_yml(
            ps3_exe.as_deref(),
        ))
    });
    let mut ps3_extracted_for_yml: Vec<(String, String)> = Vec::new();
    let mut skus: Vec<Option<String>> = Vec::with_capacity(collected.len());
    for (index, item) in collected.iter().enumerate() {
        if is_cancelled() {
            break;
        }
        let from_yml = (!item.game.wrong_platform)
            .then(|| {
                ps3_index.as_ref().and_then(|index| {
                    crate::rom_paths::lookup_yml_sku(index, &item.game.primary_path)
                })
            })
            .flatten();
        let source = if from_yml.is_some() {
            "games.yml"
        } else {
            "disc"
        };
        let sku = from_yml.or_else(|| {
            let sku = (!item.game.wrong_platform)
                .then(|| sku::extract_disc_sku(Path::new(&item.game.primary_path), system))
                .flatten();
            if let (true, Some(sku)) = (system == "ps3", &sku) {
                let key = sku::lookup_key(sku);
                let value = crate::rom_paths::yml_value_for_game(&item.game.primary_path);
                match ps3_extracted_for_yml.iter_mut().find(|(k, _)| *k == key) {
                    Some(entry) => entry.1 = value,
                    None => ps3_extracted_for_yml.push((key, value)),
                }
            }
            sku
        });
        eprintln!(
            "[launchbox-import] SKU extract {} -> {:?} ({source})",
            item.game.primary_path, sku
        );
        skus.push(sku);
        on_progress(Progress {
            phase: "matching",
            processed: index + 1,
            total: collected.len(),
            percent: band_percent(SCAN_BAND, EXTRACT_BAND, index + 1, collected.len()),
            current_file: Some(item.game.name.clone()),
            status: None,
            discovered: total_games,
            matched: 0,
            size_bytes: 0.0,
        });
    }
    if is_cancelled() {
        return cancelled(ImportResult::default());
    }
    let mut unique: Vec<String> = Vec::new();
    for sku in skus.iter().flatten() {
        if !sku.is_empty() && !unique.contains(sku) {
            unique.push(sku.clone());
        }
    }
    let lookup = fetch_shop_details_for_skus(api, &unique, language, Some(signal));
    if is_cancelled() {
        return cancelled(ImportResult::default());
    }

    // each scanned game with its serial, group and catalogue entry
    struct Enriched<'a> {
        item: &'a Scanned,
        sku: Option<String>,
        group: String,
        entry: Option<Value>,
        reason: &'static str,
    }
    let enriched: Vec<Enriched> = collected
        .iter()
        .zip(skus.iter().cloned())
        .map(|(item, sku)| {
            let group = if system == "ps3" || system == "ps4" {
                item.game.primary_path.clone()
            } else {
                format!("{}::{}", item.folder, strip_disc_marker(&item.game.name))
            };
            if item.game.wrong_platform {
                return Enriched {
                    item,
                    sku,
                    group,
                    entry: None,
                    reason: "wrong_platform",
                };
            }
            let entry = sku
                .as_deref()
                .and_then(|s| lookup.get(&sku::lookup_key(s)))
                .cloned();
            let has_entry = entry.is_some();
            let platform_ok = entry
                .as_ref()
                .is_some_and(|e| entry_matches_platform(e, system));
            let success = has_entry && platform_ok;
            Enriched {
                item,
                sku,
                group,
                entry: entry.filter(|_| success),
                reason: if success {
                    "matched"
                } else if has_entry {
                    "wrong_platform"
                } else {
                    "unmatched"
                },
            }
        })
        .collect();
    let mut canonical: HashMap<String, Value> = HashMap::new();
    for e in &enriched {
        if let Some(entry) = &e.entry {
            canonical
                .entry(e.group.clone())
                .or_insert_with(|| entry.clone());
        }
    }
    let mut matched_entries: Vec<(String, Value)> = Vec::new();
    for entry in canonical.values() {
        let id = entry
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if !matched_entries.iter().any(|(i, _)| *i == id) {
            matched_entries.push((id, entry.clone()));
        }
    }
    matched_entries.sort_by(|a, b| a.0.cmp(&b.0));
    let matched = matched_entries.len();

    // the matched and unmatched files, and each game's discs
    let mut unmatched = 0;
    let mut unmatched_files = Vec::new();
    let mut seen_unmatched: HashSet<String> = HashSet::new();
    let mut title_by_folder: HashMap<String, (String, f64)> = HashMap::new();
    let mut title_order: Vec<String> = Vec::new();
    let mut discs_by_title: HashMap<String, Vec<(String, String, Option<String>)>> = HashMap::new();
    let mut matched_size = 0.0;
    for (index, e) in enriched.iter().enumerate() {
        if is_cancelled() {
            break;
        }
        let status = if let Some(entry) = canonical.get(&e.group) {
            let title = entry
                .get("objectId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            match title_by_folder.get_mut(&title) {
                Some((_, size)) => *size += e.item.game.size_bytes,
                None => {
                    title_by_folder.insert(
                        title.clone(),
                        (e.item.folder.clone(), e.item.game.size_bytes),
                    );
                    title_order.push(title.clone());
                }
            }
            matched_size += e.item.game.size_bytes;
            let discs = discs_by_title.entry(title).or_default();
            if !discs.iter().any(|d| d.0 == e.item.game.primary_path) {
                discs.push((
                    e.item.game.primary_path.clone(),
                    e.item.game.name.clone(),
                    e.sku.clone(),
                ));
            }
            "matched"
        } else {
            if seen_unmatched.insert(e.group.clone()) {
                unmatched += 1;
                unmatched_files.push(UnmatchedFile {
                    name: e.item.game.name.clone(),
                    reason: if e.reason == "matched" {
                        "unmatched"
                    } else {
                        e.reason
                    },
                });
            }
            e.reason
        };
        on_progress(Progress {
            phase: "matching",
            processed: index + 1,
            total: enriched.len(),
            percent: band_percent(
                SCAN_BAND + EXTRACT_BAND,
                100.0 - SCAN_BAND - EXTRACT_BAND,
                index + 1,
                enriched.len(),
            ),
            current_file: Some(e.item.game.name.clone()),
            status: Some(status),
            discovered: total_games,
            matched: title_by_folder.len(),
            size_bytes: matched_size,
        });
    }

    // each folder's matched games and size
    let mut rollup: Vec<(FolderInput, f64, f64)> =
        folders.iter().map(|f| (f.clone(), 0.0, 0.0)).collect();
    for title in &title_order {
        let (folder, size) = &title_by_folder[title];
        if let Some(bucket) = rollup.iter_mut().find(|(f, _, _)| f.path == *folder) {
            bucket.1 += 1.0;
            bucket.2 += size;
        }
    }
    let file_count = rollup.iter().map(|r| r.1).sum();
    let size_bytes = rollup.iter().map(|r| r.2).sum();
    // the skipped PKGs join the unmatched list, tagged as not supported
    let unsupported_count = unsupported_packages.len();
    unmatched_files.extend(unsupported_packages.iter().map(|pkg| {
        UnmatchedFile {
            name: Path::new(&pkg.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| pkg.path.clone()),
            reason: pkg.reason,
        }
    }));
    let result = ImportResult {
        file_count,
        size_bytes,
        matched,
        unmatched,
        unmatched_files,
        unsupported_packages: unsupported_count,
        cancelled: false,
    };
    if is_cancelled() {
        return cancelled(result);
    }

    // write the matched games
    for (object_id, entry) in &matched_entries {
        if is_cancelled() {
            break;
        }
        // the region read per entry, after the cancellation check
        let discs = sku::attach_disc_regions(
            build_disc_list(
                discs_by_title
                    .get(object_id)
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
            ),
            system,
        );
        let rom_size = title_by_folder.get(object_id).map(|(_, s)| *s);
        persist_entry(
            db,
            entry,
            language,
            discs,
            default_platform(system),
            rom_size,
        );
    }
    if is_cancelled() {
        return cancelled(result);
    }
    for (folder, count, size) in &rollup {
        if is_cancelled() {
            break;
        }
        persist_rom_folder(db, system, folder, *count, *size);
    }
    if is_cancelled() {
        return cancelled(result);
    }
    reconcile_deleted_games(db, system, folders, signal);
    if is_cancelled() {
        return cancelled(result);
    }
    let ids: Vec<String> = matched_entries.iter().map(|(id, _)| id.clone()).collect();
    sync_profile_batch(db, api, &ids, Some(signal));
    if system == "ps3" && !is_cancelled() && !ps3_extracted_for_yml.is_empty() {
        crate::rom_paths::merge_write_games_yml(ps3_exe.as_deref(), &ps3_extracted_for_yml);
    }
    ImportResult {
        cancelled: is_cancelled(),
        ..result
    }
}

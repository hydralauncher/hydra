//! The memory card scan: read every card, match each save's serial with the
//! LaunchBox shop details (then the games already in the library), store
//! the records and drop those of saves that are gone.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use serde_json::Value;

use super::Console;
use super::records::{self, SaveRecord};
use crate::{config, import, sku};

#[derive(Clone, Debug, Default)]
pub struct ScanInput {
    pub auto_detect: bool,
    pub manual_paths: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Scan {
        processed: usize,
        total: usize,
        current_card: Option<String>,
    },
    Match {
        processed: usize,
        total: usize,
        current_save: String,
        matched: usize,
        unmatched: usize,
        status_matched: bool,
    },
    Done {
        card_count: usize,
        save_count: usize,
        matched: usize,
        unmatched: usize,
    },
    Cancelled {
        card_count: usize,
        save_count: usize,
    },
    Error(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Assets {
    pub object_id: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub library_image_url: Option<String>,
    pub library_hero_image_url: Option<String>,
    pub logo_image_url: Option<String>,
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::to_string)
}

pub fn map_entry_to_assets(entry: &Value) -> Assets {
    let data = entry.get("data");
    let assets = data.and_then(|d| d.get("assets"));
    let field = |k: &str| text(assets.and_then(|a| a.get(k)));
    Assets {
        object_id: text(entry.get("objectId")).unwrap_or_default(),
        title: field("title")
            .or_else(|| text(data.and_then(|d| d.get("title"))))
            .unwrap_or_default(),
        icon_url: field("iconUrl"),
        library_image_url: field("libraryImageUrl"),
        library_hero_image_url: field("libraryHeroImageUrl"),
        logo_image_url: field("logoImageUrl"),
    }
}

/// Serial -> the assets of a LaunchBox game whose shop details are cached
/// (the shop-details request can miss a serial the user already imported).
pub fn local_asset_index(db: &Db) -> HashMap<String, Assets> {
    let mut index = HashMap::new();
    let mut sku_to_object: HashMap<String, String> = HashMap::new();
    let cache: Vec<(String, Value)> = db.entries(keys::GAME_SHOP_CACHE).unwrap_or_default();
    for (key, details) in cache {
        let Some(object_id) = details.get("objectId").and_then(Value::as_str) else {
            continue;
        };
        if !key.starts_with("launchbox:") || object_id.is_empty() {
            continue;
        }
        for s in details
            .get("skus")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            sku_to_object.insert(sku::lookup_key(s), object_id.to_string());
        }
    }
    if sku_to_object.is_empty() {
        return index;
    }
    let mut by_object: HashMap<String, Value> = HashMap::new();
    let assets: Vec<(String, Value)> = db.entries(keys::GAME_SHOP_ASSETS).unwrap_or_default();
    for (key, value) in assets {
        if let Some(object_id) = value.get("objectId").and_then(Value::as_str)
            && key.starts_with("launchbox:")
            && !object_id.is_empty()
        {
            by_object.insert(object_id.to_string(), value);
        }
    }
    for (norm, object_id) in sku_to_object {
        let Some(a) = by_object.get(&object_id) else {
            continue;
        };
        index.insert(
            norm,
            Assets {
                title: text(a.get("title")).unwrap_or_default(),
                icon_url: text(a.get("iconUrl")),
                library_image_url: text(a.get("libraryImageUrl")),
                library_hero_image_url: text(a.get("libraryHeroImageUrl")),
                logo_image_url: text(a.get("logoImageUrl")),
                object_id,
            },
        );
    }
    index
}

pub fn unique_local_asset_by_prefix<'a>(
    index: &'a HashMap<String, Assets>,
    prefix: &str,
    sku_length: usize,
) -> Option<(&'a str, &'a Assets)> {
    let candidates: Vec<_> = index
        .iter()
        .filter(|(s, _)| s.len() == sku_length && s.starts_with(prefix))
        .collect();
    let objects: BTreeSet<_> = candidates.iter().map(|(_, a)| &a.object_id).collect();
    if candidates.is_empty() || objects.len() != 1 {
        return None;
    }
    candidates.first().map(|(s, a)| (s.as_str(), *a))
}

/// A card file, or a folder of cards.
fn expand_manual_path(console: Console, target: &Path) -> Vec<PathBuf> {
    let Ok(meta) = std::fs::metadata(target) else {
        return Vec::new();
    };
    if !meta.is_dir() {
        return vec![target.to_path_buf()];
    }
    // the PS1 folder scan also takes `.ps1`
    let mut extensions = console.pick_extensions().to_vec();
    if console == Console::Ps1 {
        extensions.push("ps1");
    }
    let mut names: Vec<_> = std::fs::read_dir(target)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| super::has_extension(p, &extensions))
        .collect();
    names.sort();
    names
}

/// The card files, in insertion order, no duplicates.
fn collect_card_files(
    console: Console,
    input: &ScanInput,
    executable: Option<&str>,
) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if input.auto_detect {
        files.extend(super::memcard_files(console, executable));
    }
    for manual in &input.manual_paths {
        files.extend(expand_manual_path(console, manual));
    }
    let mut seen = BTreeSet::new();
    files.retain(|f| seen.insert(f.clone()));
    files
}

/// One save read off a card.
struct Detected {
    card: String,
    label: String,
    folder_name: String,
    sku: Option<String>,
    file_count: u32,
    size_bytes: u64,
    created_ms: f64,
    modified_ms: f64,
}

fn read_card(console: Console, file: &Path) -> Vec<Detected> {
    let card = file.to_string_lossy().into_owned();
    let label = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match console {
        Console::Ps1 => super::ps1::list_saves(file)
            .map(|info| info.saves)
            .unwrap_or_default()
            .into_iter()
            .map(|s| Detected {
                card: card.clone(),
                label: label.clone(),
                folder_name: s.identifier,
                sku: s.sku,
                file_count: s.block_count as u32,
                size_bytes: s.size_bytes as u64,
                created_ms: 0.0,
                modified_ms: 0.0,
            })
            .collect(),
        Console::Ps2 => super::ps2::list_saves(file)
            .map(|info| info.saves)
            .unwrap_or_default()
            .into_iter()
            .map(|s| Detected {
                card: card.clone(),
                label: label.clone(),
                folder_name: s.folder_name,
                sku: s.sku,
                file_count: s.file_count,
                size_bytes: s.size_bytes,
                created_ms: s.created_secs as f64 * 1000.0,
                modified_ms: s.modified_secs as f64 * 1000.0,
            })
            .collect(),
    }
}

fn file_exists(path: &str) -> bool {
    std::fs::metadata(path).is_ok()
}

/// `lookup` stands in for the API's shop-details request, so tests can
/// answer it.
pub fn run(
    db: &Db,
    console: Console,
    input: &ScanInput,
    cancelled: &AtomicBool,
    lookup: &dyn Fn(&[String]) -> HashMap<String, Value>,
    emit: &mut dyn FnMut(Progress),
) {
    let config = config::get_emulator_config(db, console.platform());
    let files = collect_card_files(console, input, config.executable());
    let total = files.len();

    let mut detected = Vec::new();
    for (processed, file) in files.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            emit(Progress::Cancelled {
                card_count: total,
                save_count: detected.len(),
            });
            return;
        }
        emit(Progress::Scan {
            processed,
            total,
            current_card: file.file_name().map(|n| n.to_string_lossy().into_owned()),
        });
        detected.extend(read_card(console, file));
    }
    emit(Progress::Scan {
        processed: total,
        total,
        current_card: None,
    });

    let mut skus: Vec<String> = Vec::new();
    for d in &detected {
        if let Some(s) = d.sku.as_ref().filter(|s| !s.is_empty())
            && !skus.contains(s)
        {
            skus.push(s.clone());
        }
    }
    let lookup = lookup(&skus);
    let local = local_asset_index(db);

    let (mut matched, mut unmatched) = (0, 0);
    let sublevel = records::sublevel(console);
    for (i, d) in detected.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            emit(Progress::Cancelled {
                card_count: total,
                save_count: detected.len(),
            });
            return;
        }
        let assets = d.sku.as_ref().filter(|s| !s.is_empty()).and_then(|s| {
            let norm = sku::lookup_key(s);
            lookup
                .get(&norm)
                .map(map_entry_to_assets)
                .or_else(|| local.get(&norm).cloned())
        });
        if assets.is_some() {
            matched += 1;
        } else {
            unmatched += 1;
        }
        let record = SaveRecord {
            card_file_path: d.card.clone(),
            card_label: d.label.clone(),
            hostname: None,
            folder_name: d.folder_name.clone(),
            sku: d.sku.clone(),
            object_id: assets.as_ref().map(|a| a.object_id.clone()),
            shop: assets.as_ref().map(|_| "launchbox".to_string()),
            // the assets' title, none when empty
            title: assets
                .as_ref()
                .map(|a| a.title.clone())
                .filter(|t| !t.is_empty()),
            icon_url: assets.as_ref().and_then(|a| a.icon_url.clone()),
            library_image_url: assets.as_ref().and_then(|a| a.library_image_url.clone()),
            library_hero_image_url: assets
                .as_ref()
                .and_then(|a| a.library_hero_image_url.clone()),
            logo_image_url: assets.as_ref().and_then(|a| a.logo_image_url.clone()),
            file_count: d.file_count,
            size_bytes: d.size_bytes as f64,
            created_at: d.created_ms,
            modified_at: d.modified_ms,
            detected_at: config::now_ms(),
        };
        let _ = db.put_in(sublevel, &record.key(), &record);
        emit(Progress::Match {
            processed: i + 1,
            total: detected.len(),
            current_save: d.folder_name.clone(),
            status_matched: assets.is_some(),
            matched,
            unmatched,
        });
    }

    // drop the records of saves gone from a scanned card, and of cards that
    // no longer exist
    let scanned: BTreeSet<String> = files
        .iter()
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    let detected_keys: BTreeSet<String> = detected
        .iter()
        .map(|d| records::record_key(&d.card, &d.folder_name))
        .collect();
    let stored: Vec<(String, SaveRecord)> = db.entries(sublevel).unwrap_or_default();
    for (key, record) in stored {
        let stale = if scanned.contains(&record.card_file_path) {
            !detected_keys.contains(&key)
        } else {
            !file_exists(&record.card_file_path)
        };
        if stale {
            let _ = db.delete_in(sublevel, &key);
        }
    }

    emit(Progress::Done {
        card_count: total,
        save_count: detected.len(),
        matched,
        unmatched,
    });
}

/// The API's shop-details request, for the scan.
pub fn api_lookup<'a>(
    api: &'a HydraApi,
    language: &'a str,
    cancelled: &'a AtomicBool,
) -> impl Fn(&[String]) -> HashMap<String, Value> + 'a {
    move |skus| import::fetch_shop_details_for_skus(api, skus, language, Some(cancelled))
}

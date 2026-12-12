//! Which local state file each cloud state id is, kept in the
//! `cloud-save-retroarch-bindings` sublevel (the Electron app's keys and
//! JSON).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use hydra_cloud_save::emulator::{self, resolve};
use hydra_cloud_save::error::Result;
use hydra_cloud_save::model::SnapshotFile;
use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StateBinding {
    pub id: String,
    pub path: String,
    pub slot: String,
    pub hash: String,
}

/// One file of a battery source's `files`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryFile {
    pub relative_path: String,
    pub path: String,
    pub hash: String,
    pub last_modified_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryCandidate {
    pub rom_path: String,
    pub files: Vec<BatteryFile>,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BindingRecord {
    pub version: u32,
    pub active_rom_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_battery_signature: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_legacy_battery_raw_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery_sources: Option<Vec<BatteryCandidate>>,
    pub states: Vec<StateBinding>,
}

impl Default for BindingRecord {
    fn default() -> Self {
        BindingRecord {
            version: 1,
            active_rom_path: None,
            selected_battery_signature: None,
            selected_legacy_battery_raw_path: None,
            battery_sources: None,
            states: Vec::new(),
        }
    }
}

fn is_lower_hex64(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn game_str<'a>(game: &'a Value, key: &str) -> &'a str {
    game.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The record's key: the JSON array `[userId, shop, objectId, "retroarch-v2"]`.
fn binding_key(db: &Db, game: &Value) -> Result<String> {
    let user_id = db
        .get::<Value>(keys::USER)
        .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.is_empty())
        .ok_or("cloud_save_user_required")?;
    Ok(serde_json::to_string(&[
        user_id.as_str(),
        game_str(game, "shop"),
        game_str(game, "objectId"),
        "retroarch-v2",
    ])
    .unwrap_or_default())
}

/// A record that doesn't validate reads as empty.
pub fn load(db: &Db, game: &Value) -> Result<BindingRecord> {
    let key = binding_key(db, game)?;
    let stored: Option<BindingRecord> = db.get_in(keys::CLOUD_SAVE_RETROARCH_BINDINGS, &key);
    Ok(stored
        .filter(|r| {
            r.version == 1
                && r.states.iter().all(|s| {
                    is_lower_hex64(&s.id)
                        && Path::new(&s.path).is_absolute()
                        && super::layout::is_state_suffix(&s.slot)
                        && is_lower_hex64(&s.hash)
                })
        })
        .unwrap_or_default())
}

pub fn save(db: &Db, game: &Value, record: &BindingRecord) -> Result<()> {
    let key = binding_key(db, game)?;
    Ok(db.put_in(keys::CLOUD_SAVE_RETROARCH_BINDINGS, &key, record)?)
}

#[derive(Clone, Debug)]
pub struct ObservedState {
    pub path: String,
    pub slot: String,
    pub hash: String,
}

fn random_id() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn resolved(path: &str) -> String {
    resolve(Path::new(path)).to_string_lossy().into_owned()
}

/// Each state on disk keeps its id (or takes the one cloud state with its
/// bytes, or one it shares bytes with, or a new one); states not seen stay
/// bound.
pub fn reconcile(
    game: &Value,
    current: &BindingRecord,
    observed: &[ObservedState],
    remote_files: &[SnapshotFile],
) -> BindingRecord {
    let shop = game_str(game, "shop");
    let object_id = game_str(game, "objectId");
    let existing_by_path: HashMap<String, &StateBinding> = current
        .states
        .iter()
        .map(|s| (resolved(&s.path), s))
        .collect();
    let mut remote_by_hash: HashMap<&str, Vec<String>> = HashMap::new();
    let mut remote_ids: HashSet<String> = HashSet::new();
    for file in remote_files {
        let Some(id) = emulator::remote_state_id(shop, object_id, file) else {
            continue;
        };
        if file.relative_path.ends_with(".png") {
            continue;
        }
        remote_ids.insert(id.clone());
        let ids = remote_by_hash.entry(file.hash.as_str()).or_default();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut next: Vec<StateBinding> = Vec::new();
    let mut ids_by_hash: HashMap<String, String> = HashMap::new();
    let mut hash_by_id: HashMap<String, String> = HashMap::new();
    for state in &current.states {
        ids_by_hash
            .entry(state.hash.clone())
            .or_insert_with(|| state.id.clone());
    }
    for state in observed {
        let file_path = resolved(&state.path);
        let previous = existing_by_path.get(&file_path);
        let remote_match = remote_by_hash
            .get(state.hash.as_str())
            .filter(|ids| ids.len() == 1)
            .map(|ids| ids[0].clone());
        let mut id = previous
            .filter(|p| remote_ids.contains(&p.id))
            .map(|p| p.id.clone())
            .or(remote_match)
            .or_else(|| previous.map(|p| p.id.clone()))
            .or_else(|| ids_by_hash.get(&state.hash).cloned())
            .unwrap_or_else(random_id);
        if hash_by_id.get(&id).is_some_and(|h| *h != state.hash) {
            id = random_id();
        }
        hash_by_id.insert(id.clone(), state.hash.clone());
        ids_by_hash.insert(state.hash.clone(), id.clone());
        next.push(StateBinding {
            id,
            path: file_path,
            slot: state.slot.clone(),
            hash: state.hash.clone(),
        });
    }
    let observed_paths: HashSet<String> = next.iter().map(|s| s.path.clone()).collect();
    next.extend(
        current
            .states
            .iter()
            .filter(|s| !observed_paths.contains(&s.path))
            .cloned(),
    );
    BindingRecord {
        states: next,
        ..current.clone()
    }
}

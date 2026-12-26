//! What the achievement watcher knows about each game while the app runs:
//! the definitions and merged unlocks (never persisted), the definitions'
//! fetch from the API with their ETag, and how unlock lists merge.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use hydra_db::{Db, keys};
use serde_json::{Value, json};

use crate::api::{ApiError, Conditional, HydraApi, Options};

/// An unlock, `{ name, unlockTime, hardcoreUnlockTime }` in JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredUnlock {
    pub name: String,
    /// Milliseconds since the epoch.
    pub unlock_time: i64,
    pub hardcore_unlock_time: Option<i64>,
}

impl StoredUnlock {
    pub fn new(name: impl Into<String>, unlock_time: i64) -> Self {
        Self {
            name: name.into(),
            unlock_time,
            hardcore_unlock_time: None,
        }
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let name = value.get("name")?.as_str()?.to_string();
        Some(Self {
            name,
            unlock_time: value
                .get("unlockTime")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as i64,
            hardcore_unlock_time: value
                .get("hardcoreUnlockTime")
                .and_then(Value::as_f64)
                .map(|t| t as i64),
        })
    }

    pub fn to_json(&self) -> Value {
        let mut value = json!({ "name": self.name, "unlockTime": self.unlock_time });
        if let Some(hardcore) = self.hardcore_unlock_time {
            value["hardcoreUnlockTime"] = json!(hardcore);
        }
        value
    }
}

/// One game's entry.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    /// The achievement definitions as the API sends them.
    pub definitions: Vec<Value>,
    pub unlocked: Vec<StoredUnlock>,
    /// The language the definitions were fetched in (None: not fetched).
    pub language: Option<String>,
    /// The definitions' ETag.
    pub etag: Option<String>,
}

#[derive(Clone, Default)]
struct Definitions {
    json: Arc<[u8]>,
    count: usize,
}

impl Definitions {
    fn new(definitions: &[Value]) -> Self {
        if definitions.is_empty() {
            return Self::default();
        }
        match serde_json::to_vec(definitions) {
            Ok(json) => Self {
                json: json.into(),
                count: definitions.len(),
            },
            Err(error) => {
                log::error!("Failed to store achievement definitions: {error}");
                Self::default()
            }
        }
    }

    fn to_values(&self) -> Vec<Value> {
        if self.count == 0 {
            return Vec::new();
        }
        serde_json::from_slice(&self.json).unwrap_or_else(|error| {
            log::error!("Failed to read achievement definitions: {error}");
            Vec::new()
        })
    }

    fn keys(&self) -> HashSet<String> {
        self.to_values().iter().map(definition_key).collect()
    }
}

#[derive(Clone, Default)]
struct Stored {
    definitions: Definitions,
    unlocked: Vec<StoredUnlock>,
    language: Option<String>,
    etag: Option<String>,
}

impl From<Entry> for Stored {
    fn from(entry: Entry) -> Self {
        Self {
            definitions: Definitions::new(&entry.definitions),
            unlocked: entry.unlocked,
            language: entry.language,
            etag: entry.etag,
        }
    }
}

impl From<Stored> for Entry {
    fn from(stored: Stored) -> Self {
        Self {
            definitions: stored.definitions.to_values(),
            unlocked: stored.unlocked,
            language: stored.language,
            etag: stored.etag,
        }
    }
}

/// The in-memory store, keyed `shop:objectId`.
#[derive(Default)]
pub struct Memory {
    entries: Mutex<HashMap<String, Stored>>,
    resets: Mutex<HashMap<String, u64>>,
    revisions: Mutex<Revisions>,
}

#[derive(Default)]
struct Revisions {
    games: HashMap<String, u64>,
    cleared: u64,
}

fn key(shop: &str, object_id: &str) -> String {
    format!("{shop}:{object_id}")
}

impl Memory {
    fn touch(&self, key: &str) {
        if let Ok(mut revisions) = self.revisions.lock() {
            *revisions.games.entry(key.to_string()).or_default() += 1;
        }
    }

    /// Changes whenever this game's entry (or the whole store) changes.
    pub fn revision(&self, shop: &str, object_id: &str) -> (u64, u64) {
        self.revisions
            .lock()
            .map(|revisions| {
                (
                    revisions.cleared,
                    revisions
                        .games
                        .get(&key(shop, object_id))
                        .copied()
                        .unwrap_or_default(),
                )
            })
            .unwrap_or_default()
    }

    fn stored(&self, shop: &str, object_id: &str) -> Option<Stored> {
        self.entries
            .lock()
            .ok()?
            .get(&key(shop, object_id))
            .cloned()
    }

    pub fn get(&self, shop: &str, object_id: &str) -> Option<Entry> {
        self.stored(shop, object_id).map(Entry::from)
    }

    pub fn set(&self, shop: &str, object_id: &str, entry: Entry) {
        let entry = Stored::from(entry);
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(key(shop, object_id), entry);
            self.touch(&key(shop, object_id));
        }
    }

    /// New unlocks, the definitions kept.
    pub fn set_unlocked(&self, shop: &str, object_id: &str, unlocked: Vec<StoredUnlock>) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.entry(key(shop, object_id)).or_default().unlocked = unlocked;
            self.touch(&key(shop, object_id));
        }
    }

    /// New unlocks, only when the game already has an entry.
    pub fn update_unlocked(&self, shop: &str, object_id: &str, unlocked: Vec<StoredUnlock>) {
        if let Ok(mut entries) = self.entries.lock()
            && let Some(entry) = entries.get_mut(&key(shop, object_id))
        {
            entry.unlocked = unlocked;
            self.touch(&key(shop, object_id));
        }
    }

    pub fn reset_generation(&self, shop: &str, object_id: &str) -> u64 {
        self.resets
            .lock()
            .ok()
            .and_then(|resets| resets.get(&key(shop, object_id)).copied())
            .unwrap_or_default()
    }

    pub fn reset_unlocked(&self, shop: &str, object_id: &str) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        if let Ok(mut resets) = self.resets.lock() {
            *resets.entry(key(shop, object_id)).or_default() += 1;
        }
        if let Some(entry) = entries.get_mut(&key(shop, object_id)) {
            entry.unlocked = Vec::new();
        }
        self.touch(&key(shop, object_id));
    }

    pub(crate) fn merge_unlocked_since(
        &self,
        shop: &str,
        object_id: &str,
        generation: u64,
        remote: Vec<StoredUnlock>,
        include_local: bool,
    ) -> (Vec<StoredUnlock>, Option<(u64, u64)>) {
        let Ok(mut entries) = self.entries.lock() else {
            return (remote, None);
        };
        let game_key = key(shop, object_id);
        let entry = entries.get_mut(&game_key);
        let unlocked = match entry.as_ref() {
            Some(entry) if include_local => merge_unlocked_lists(&remote, &entry.unlocked),
            _ => remote,
        };
        if self.reset_generation(shop, object_id) != generation {
            return (unlocked, None);
        }
        if let Some(entry) = entry {
            entry.unlocked.clone_from(&unlocked);
            self.touch(&game_key);
        }
        (unlocked, Some(self.revision(shop, object_id)))
    }

    pub fn unlocked(&self, shop: &str, object_id: &str) -> Vec<StoredUnlock> {
        self.stored(shop, object_id)
            .map(|e| e.unlocked)
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        entries.clear();
        if let Ok(mut revisions) = self.revisions.lock() {
            revisions.cleared += 1;
        }
    }

    /// Every entry, keyed `shop:objectId`.
    pub fn all(&self) -> Vec<(String, Entry)> {
        let stored: Vec<(String, Stored)> = self
            .entries
            .lock()
            .map(|entries| {
                entries
                    .iter()
                    .map(|(k, e)| (k.clone(), e.clone()))
                    .collect()
            })
            .unwrap_or_default();
        stored
            .into_iter()
            .map(|(key, stored)| (key, stored.into()))
            .collect()
    }

    pub fn delete(&self, shop: &str, object_id: &str) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.remove(&key(shop, object_id));
            self.touch(&key(shop, object_id));
        }
    }
}

/// The app's memory store.
pub fn memory() -> &'static Memory {
    static MEMORY: OnceLock<Memory> = OnceLock::new();
    MEMORY.get_or_init(Memory::default)
}

/// Remote unlocks first, then the local-only ones.
pub fn merge_unlocked_lists(remote: &[StoredUnlock], local: &[StoredUnlock]) -> Vec<StoredUnlock> {
    let remote_names: HashSet<String> = remote.iter().map(|a| a.name.to_uppercase()).collect();
    remote
        .iter()
        .cloned()
        .chain(
            local
                .iter()
                .filter(|a| !remote_names.contains(&a.name.to_uppercase()))
                .cloned(),
        )
        .collect()
}

/// A Steam sync's unlocks go into the entry; its definitions stay when the
/// API's (fetched in a language) are there, else Steam's catalogue takes
/// their place (when it has any).
pub fn with_steam_catalogue(
    current: Option<Entry>,
    catalogue: Vec<Value>,
    unlocked: Vec<StoredUnlock>,
) -> Entry {
    let current = match current {
        Some(current) if current.language.is_some() && !current.definitions.is_empty() => {
            return Entry {
                unlocked,
                ..current
            };
        }
        current => current,
    };
    Entry {
        definitions: if catalogue.is_empty() {
            current.map(|c| c.definitions).unwrap_or_default()
        } else {
            catalogue
        },
        unlocked,
        language: None,
        etag: None,
    }
}

/// Steam's unlocks that have a time, as local unlocks (the time read as
/// RFC 3339; an unreadable one is 0).
pub fn steam_unlocks_to_local(
    achievements: &[crate::steam_sync::SourceAchievement],
) -> Vec<StoredUnlock> {
    achievements
        .iter()
        .filter(|a| a.unlocked)
        .filter_map(|a| {
            let time = a.unlock_time.as_deref().filter(|t| !t.is_empty())?;
            let millis = chrono::DateTime::parse_from_rfc3339(time)
                .map(|t| t.timestamp_millis())
                .unwrap_or(0);
            Some(StoredUnlock::new(a.name.clone(), millis))
        })
        .collect()
}

/// The `language` LevelDB key (utf8), "en" when empty.
pub fn language(db: &Db) -> String {
    db.get_utf8(keys::LANGUAGE)
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "en".into())
}

/// A game's definitions, from memory when `use_cached` and the language
/// matches, else from the API (a 304 keeps the stored ones). Only a
/// signed-out user is an error; other failures give the stored list.
pub fn game_achievement_data(
    api: &HydraApi,
    db: &Db,
    memory: &Memory,
    shop: &str,
    object_id: &str,
    use_cached: bool,
) -> Result<Vec<Value>, ApiError> {
    if shop == "custom" {
        return Ok(Vec::new());
    }
    let cached = memory.stored(shop, object_id);
    let language = language(db);
    let cached_language = cached.as_ref().and_then(|c| c.language.clone());
    if use_cached
        && let Some(cached) = &cached
        && cached_language.as_deref() == Some(language.as_str())
    {
        return Ok(cached.definitions.to_values());
    }
    let stored = || {
        cached
            .as_ref()
            .map(|c| c.definitions.to_values())
            .unwrap_or_default()
    };
    let etag = cached
        .as_ref()
        .filter(|_| cached_language.as_deref() == Some(language.as_str()))
        .and_then(|c| c.etag.clone());
    match api.get_conditional(
        &format!("/games/{shop}/{object_id}/achievements"),
        &[("language", language.clone())],
        etag.as_deref(),
        Options::default(),
    ) {
        Ok(Conditional::NotModified) => Ok(stored()),
        Ok(Conditional::Fresh { body, etag }) => {
            let fetched = match body {
                Value::Array(fetched) => fetched,
                _ => Vec::new(),
            };
            let definitions = if !fetched.is_empty() || shop == "epic" {
                fetched
            } else {
                stored()
            };
            memory.set(
                shop,
                object_id,
                Entry {
                    unlocked: memory.unlocked(shop, object_id),
                    definitions: definitions.clone(),
                    language: Some(language),
                    etag,
                },
            );
            Ok(definitions)
        }
        Err(ApiError::NotLoggedIn) => Err(ApiError::NotLoggedIn),
        Err(error) => {
            log::error!("Failed to get game achievements for {object_id}: {error}");
            Ok(stored())
        }
    }
}

/// A game's achievement count: the larger of the definitions in memory and
/// the stored count.
pub fn resolve_achievement_count(
    memory: &Memory,
    shop: &str,
    object_id: &str,
    persisted: Option<f64>,
) -> f64 {
    let in_memory = memory
        .stored(shop, object_id)
        .map_or(0, |entry| entry.definitions.count) as f64;
    in_memory.max(persisted.unwrap_or(0.0))
}

/// A game's unlocked count: the larger of the unlocks in memory (with a
/// time, and among the definitions when there are any) and the stored
/// count.
pub fn resolve_unlocked_achievement_count(
    memory: &Memory,
    shop: &str,
    object_id: &str,
    remote: Option<f64>,
) -> f64 {
    let local = memory.stored(shop, object_id).map_or(0, |entry| {
        if !entry.unlocked.iter().any(|unlock| unlock.unlock_time > 0) {
            return 0;
        }
        let names = entry.definitions.keys();
        entry
            .unlocked
            .iter()
            .filter(|unlock| unlock.unlock_time > 0)
            .filter(|unlock| names.is_empty() || names.contains(&unlock.name.to_uppercase()))
            .count()
    }) as f64;
    local.max(remote.unwrap_or(0.0))
}

/// A definition's `name`, uppercased for lookups.
pub fn definition_key(definition: &Value) -> String {
    definition
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_reads_back_as_it_was_set() {
        let memory = Memory::default();
        let definitions = vec![
            json!({ "name": "Ach_1", "points": 12.3, "hidden": false, "icon": null }),
            json!({ "points": 5, "name": "ach_é", "tags": ["a", { "b": 1 }] }),
        ];
        let unlocked = vec![
            StoredUnlock::new("ACH_1", 10),
            StoredUnlock::new("ach_1", 0),
            StoredUnlock::new("other", 10),
        ];
        memory.set(
            "steam",
            "1",
            Entry {
                definitions: definitions.clone(),
                unlocked: unlocked.clone(),
                language: Some("en".into()),
                etag: Some("tag".into()),
            },
        );
        let entry = memory.get("steam", "1").unwrap();
        assert_eq!(entry.definitions, definitions);
        assert_eq!(entry.unlocked, unlocked);
        assert_eq!(entry.language.as_deref(), Some("en"));
        assert_eq!(entry.etag.as_deref(), Some("tag"));
        assert_eq!(memory.all()[0].1.definitions, definitions);
        assert_eq!(resolve_achievement_count(&memory, "steam", "1", None), 2.0);
        let count = resolve_unlocked_achievement_count(&memory, "steam", "1", None);
        assert_eq!(count, 1.0);

        memory.set_unlocked("steam", "1", Vec::new());
        assert_eq!(memory.get("steam", "1").unwrap().definitions, definitions);
        assert!(memory.unlocked("steam", "1").is_empty());
        memory.set_unlocked("steam", "2", unlocked.clone());
        assert!(memory.get("steam", "2").unwrap().definitions.is_empty());
        let count = resolve_unlocked_achievement_count(&memory, "steam", "2", None);
        assert_eq!(count, 2.0);
    }
}

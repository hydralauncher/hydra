//! Local data in the Electron app's LevelDB layout, so Hydra reads an existing
//! install's data.
//!
//! The Electron app stores JSON values with `classic-level` (C++ LevelDB).
//! Top-level keys are plain strings (`userPreferences`, `auth`, …) and
//! sublevels prefix their keys the way `abstract-level` does:
//! `!<sublevel>!<key>` (`!games!steam:1030300`). Key names are in [`keys`].
//!
//! Hydra never writes the Electron app's database. On first run [`import`]
//! copies it (and the Electron app's `localStorage`) into Hydra's folder; from
//! then on the copy is Hydra's database.

pub mod import;
pub mod keys;
pub mod local_storage;
pub mod paths;

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusty_leveldb::{DB, LdbIterator, Options, StatusCode};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<rusty_leveldb::Status> for Error {
    fn from(status: rusty_leveldb::Status) -> Self {
        Error(format!("leveldb: {status}"))
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Error(format!("json: {error}"))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// `abstract-level`'s sublevel key: `!name!key`.
pub fn sublevel_key(sublevel: &str, key: &str) -> String {
    format!("!{sublevel}!{key}")
}

fn sublevel_prefix(sublevel: &str) -> String {
    format!("!{sublevel}!")
}

const BLOCK_CACHE_BYTES: usize = 2 * 1024 * 1024;
const SCAN_CHUNK_BYTES: usize = 2 * 1024 * 1024;
const REMEMBERED_CHANGES: usize = 64;

#[derive(Default)]
struct Changes {
    generation: u64,
    recent: VecDeque<String>,
}

impl Changes {
    fn record(&mut self, key: &str) {
        self.generation += 1;
        if self.recent.len() == REMEMBERED_CHANGES {
            self.recent.pop_front();
        }
        self.recent.push_back(key.to_string());
    }

    fn since(&self, generation: u64) -> Option<Vec<String>> {
        let count = usize::try_from(self.generation.checked_sub(generation)?).ok()?;
        let skipped = self.recent.len().checked_sub(count)?;
        let mut keys: Vec<String> = self.recent.iter().skip(skipped).cloned().collect();
        keys.sort_unstable();
        keys.dedup();
        Some(keys)
    }
}

pub struct SublevelCache<T> {
    sublevel: &'static str,
    generation: Option<u64>,
    entries: BTreeMap<String, T>,
}

impl<T> SublevelCache<T> {
    pub fn new(sublevel: &'static str) -> Self {
        Self {
            sublevel,
            generation: None,
            entries: BTreeMap::new(),
        }
    }

    pub fn entries(&self) -> &BTreeMap<String, T> {
        &self.entries
    }

    pub fn generation(&self) -> Option<u64> {
        self.generation
    }

    pub fn refresh<V: DeserializeOwned>(
        &mut self,
        db: &Db,
        parse: impl Fn(&str, V) -> Option<T>,
    ) -> Result<()> {
        let (generation, changed) = db.changes_since(self.sublevel, self.generation);
        if self.generation == Some(generation) {
            return Ok(());
        }
        match changed {
            Some(keys) => {
                for key in keys {
                    let entry = db
                        .get_in::<V>(self.sublevel, &key)
                        .and_then(|value| parse(&key, value));
                    match entry {
                        Some(entry) => {
                            self.entries.insert(key, entry);
                        }
                        None => {
                            self.entries.remove(&key);
                        }
                    }
                }
            }
            None => {
                let mut entries = BTreeMap::new();
                db.for_each::<V>(self.sublevel, |key, value| {
                    if let Some(entry) = parse(key, value) {
                        entries.insert(key.to_string(), entry);
                    }
                })?;
                self.entries = entries;
            }
        }
        self.generation = Some(generation);
        Ok(())
    }
}

#[derive(Default)]
struct RawChunk {
    bytes: Vec<u8>,
    ends: Vec<(usize, usize)>,
}

impl RawChunk {
    fn entry(&self, index: usize) -> (&[u8], &[u8]) {
        let start = index
            .checked_sub(1)
            .map_or(0, |previous| self.ends[previous].1);
        let (key_end, value_end) = self.ends[index];
        (&self.bytes[start..key_end], &self.bytes[key_end..value_end])
    }
}

#[derive(Default)]
pub struct RawEntries {
    chunks: Vec<RawChunk>,
}

impl RawEntries {
    fn push(&mut self, key: &[u8], value: &[u8]) {
        let size = key.len() + value.len();
        let full = self
            .chunks
            .last()
            .is_none_or(|chunk| chunk.bytes.len() + size > SCAN_CHUNK_BYTES);
        if full {
            let capacity = if self.chunks.is_empty() {
                size
            } else {
                size.max(SCAN_CHUNK_BYTES)
            };
            self.chunks.push(RawChunk {
                bytes: Vec::with_capacity(capacity),
                ends: Vec::new(),
            });
        }
        let Some(chunk) = self.chunks.last_mut() else {
            return;
        };
        chunk.bytes.extend_from_slice(key);
        let key_end = chunk.bytes.len();
        chunk.bytes.extend_from_slice(value);
        chunk.ends.push((key_end, chunk.bytes.len()));
    }

    pub fn len(&self) -> usize {
        self.chunks.iter().map(|chunk| chunk.ends.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &[u8])> {
        self.chunks
            .iter()
            .flat_map(|chunk| (0..chunk.ends.len()).map(|index| chunk.entry(index)))
    }

    pub fn get(&self, key: &str) -> Option<&[u8]> {
        let key = key.as_bytes();
        let after = self.chunks.partition_point(|chunk| chunk.entry(0).0 <= key);
        let chunk = &self.chunks[after.checked_sub(1)?];
        let (mut low, mut high) = (0, chunk.ends.len());
        while low < high {
            let middle = low + (high - low) / 2;
            let (found, value) = chunk.entry(middle);
            match found.cmp(key) {
                Ordering::Equal => return Some(value),
                Ordering::Less => low = middle + 1,
                Ordering::Greater => high = middle,
            }
        }
        None
    }

    fn drain(self, mut entry: impl FnMut(&[u8], &[u8])) {
        for chunk in self.chunks {
            for index in 0..chunk.ends.len() {
                let (key, value) = chunk.entry(index);
                entry(key, value);
            }
        }
    }
}

const BACKUP_PREFIX: &str = "damaged-";
const BACKUP_MAX_AGE_MILLIS: u128 = 30 * 24 * 60 * 60 * 1000;
const COMPACTION_FLOOR: u64 = 16 * 1024 * 1024;

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
        .sum()
}

fn compact_if_bloated(db: &mut DB, path: &Path) {
    let size = dir_size(path);
    let baseline = db
        .get(keys::DATABASE_COMPACTED_SIZE.as_bytes())
        .and_then(|bytes| serde_json::from_slice::<u64>(&bytes).ok())
        .unwrap_or(0);
    if size < COMPACTION_FLOOR || size <= baseline.saturating_mul(2) {
        return;
    }
    let started = std::time::Instant::now();
    for _ in 0..2 {
        if let Err(error) = db.compact_range(&[0x00], &[0xff; 64]) {
            log::warn!("hydra-db: compaction failed: {error}");
            return;
        }
    }
    let after = dir_size(path);
    log::info!(
        "hydra-db: compacted {} from {size} to {after} bytes in {} ms",
        path.display(),
        started.elapsed().as_millis()
    );
    if let Ok(value) = serde_json::to_vec(&after) {
        let _ = db.put(keys::DATABASE_COMPACTED_SIZE.as_bytes(), &value);
        let _ = db.flush();
    }
}

fn options() -> Options {
    Options {
        create_if_missing: true,
        block_cache_capacity_bytes: BLOCK_CACHE_BYTES,
        ..Options::default()
    }
}

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis())
}

fn remove_backups(path: &Path, should_remove: impl Fn(&str) -> bool) -> std::io::Result<()> {
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_string_lossy()
            .strip_prefix(BACKUP_PREFIX)
            .is_some_and(&should_remove)
        {
            std::fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

fn remove_expired_backups(path: &Path) {
    let now = now_millis();
    let expired = |created: &str| {
        created
            .parse::<u128>()
            .is_ok_and(|created| now.saturating_sub(created) > BACKUP_MAX_AGE_MILLIS)
    };
    if let Err(error) = remove_backups(path, expired) {
        log::warn!("hydra-db: could not remove an expired backup: {error}");
    }
}

fn sync_backup(backup: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(backup)? {
        std::fs::OpenOptions::new()
            .write(true)
            .open(entry?.path())?
            .sync_all()?;
    }
    #[cfg(unix)]
    for dir in [Some(backup), backup.parent()].into_iter().flatten() {
        std::fs::File::open(dir)?.sync_all()?;
    }
    Ok(())
}

fn repair(path: &Path) -> Result<()> {
    let created = now_millis().to_string();
    let backup = path.join(format!("{BACKUP_PREFIX}{created}"));
    let repaired = local_storage::copy_dir_without_lock(path, &backup)
        .and_then(|()| {
            sync_backup(&backup).map_err(|e| Error(format!("{}: {e}", backup.display())))
        })
        .and_then(|()| Ok(DB::repair(path, options())?));
    if repaired.is_err() {
        let _ = std::fs::remove_dir_all(&backup);
    }
    repaired?;
    if let Err(error) = remove_backups(path, |other| other != created) {
        log::warn!("hydra-db: could not remove an older backup: {error}");
    }
    log::warn!(
        "hydra-db: rebuilt {}, the damaged files are in {}",
        path.display(),
        backup.display()
    );
    Ok(())
}

/// One LevelDB, shared by every worker. LevelDB itself is single-writer, so
/// calls are serialized; each is a few microseconds.
pub struct Db {
    inner: Mutex<DB>,
    changes: Mutex<HashMap<String, Changes>>,
    path: PathBuf,
}

impl Db {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        std::fs::create_dir_all(&path).map_err(|e| Error(format!("{}: {e}", path.display())))?;
        let mut db = match DB::open(&path, options()) {
            Err(error) if matches!(error.code, StatusCode::Corruption | StatusCode::NotFound) => {
                log::error!("hydra-db: {} is damaged: {error}", path.display());
                repair(&path)?;
                DB::open(&path, options())?
            }
            result => result?,
        };
        remove_expired_backups(&path);
        compact_if_bloated(&mut db, &path);
        Ok(Db {
            inner: Mutex::new(db),
            changes: Mutex::default(),
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn remove_backups(&self) -> std::io::Result<()> {
        remove_backups(&self.path, |_| true)
    }

    fn record_change(&self, key: &str) {
        let Some((sublevel, key)) = key.strip_prefix('!').and_then(|k| k.split_once('!')) else {
            return;
        };
        let mut changes = self
            .changes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match changes.get_mut(sublevel) {
            Some(changes) => changes.record(key),
            None => changes.entry(sublevel.to_string()).or_default().record(key),
        }
    }

    fn changes_since(&self, sublevel: &str, known: Option<u64>) -> (u64, Option<Vec<String>>) {
        let changes = self
            .changes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(changes) = changes.get(sublevel) else {
            return (0, None);
        };
        (
            changes.generation,
            known.and_then(|known| changes.since(known)),
        )
    }

    fn get_raw(&self, key: &str) -> Option<Vec<u8>> {
        let mut db = self.inner.lock().ok()?;
        db.get(key.as_bytes()).map(|bytes| bytes.to_vec())
    }

    fn put_raw(&self, key: &str, value: &[u8]) -> Result<()> {
        let mut db = self.inner.lock().map_err(|_| Error("poisoned".into()))?;
        self.record_change(key);
        db.put(key.as_bytes(), value)?;
        db.flush()?;
        Ok(())
    }

    /// A top-level key's value, read as JSON.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let bytes = self.get_raw(key)?;
        serde_json::from_slice(&bytes).ok()
    }

    /// A top-level key's value stored as plain text.
    pub fn get_utf8(&self, key: &str) -> Option<String> {
        self.get_raw(key)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Stores a top-level value as plain text.
    pub fn put_utf8(&self, key: &str, value: &str) -> Result<()> {
        self.put_raw(key, value.as_bytes())
    }

    pub fn get_value(&self, key: &str) -> Option<Value> {
        self.get(key)
    }

    pub fn put<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.put_raw(key, &serde_json::to_vec(value)?)
    }

    pub fn delete(&self, key: &str) -> Result<()> {
        let mut db = self.inner.lock().map_err(|_| Error("poisoned".into()))?;
        self.record_change(key);
        db.delete(key.as_bytes())?;
        db.flush()?;
        Ok(())
    }

    /// A sublevel key's value, read as JSON.
    pub fn get_in<T: DeserializeOwned>(&self, sublevel: &str, key: &str) -> Option<T> {
        self.get(&sublevel_key(sublevel, key))
    }

    pub fn put_in<T: Serialize>(&self, sublevel: &str, key: &str, value: &T) -> Result<()> {
        self.put(&sublevel_key(sublevel, key), value)
    }

    pub fn delete_in(&self, sublevel: &str, key: &str) -> Result<()> {
        self.delete(&sublevel_key(sublevel, key))
    }

    /// Changes a sublevel key's JSON value under one lock, so a delete
    /// can't land between the read and the write and be undone. False
    /// (nothing written) when the key is missing.
    pub fn update_in(
        &self,
        sublevel: &str,
        key: &str,
        update: impl FnOnce(&mut Value),
    ) -> Result<bool> {
        let key = sublevel_key(sublevel, key);
        let mut db = self.inner.lock().map_err(|_| Error("poisoned".into()))?;
        let Some(bytes) = db.get(key.as_bytes()) else {
            return Ok(false);
        };
        let mut value: Value = serde_json::from_slice(&bytes)?;
        update(&mut value);
        self.record_change(&key);
        db.put(key.as_bytes(), &serde_json::to_vec(&value)?)?;
        db.flush()?;
        Ok(true)
    }

    /// Every `(key, value)` of a sublevel in key order. Values that aren't
    /// valid JSON for `T` are skipped (logged).
    pub fn entries<T: DeserializeOwned>(&self, sublevel: &str) -> Result<Vec<(String, T)>> {
        let mut out = Vec::new();
        self.for_each(sublevel, |key, value| out.push((key.to_string(), value)))?;
        Ok(out)
    }

    pub fn for_each<T: DeserializeOwned>(
        &self,
        sublevel: &str,
        mut entry: impl FnMut(&str, T),
    ) -> Result<()> {
        self.raw_entries(sublevel, |_| true)?.drain(|key, value| {
            let key = String::from_utf8_lossy(key);
            match serde_json::from_slice::<T>(value) {
                Ok(value) => entry(&key, value),
                Err(err) => log::info!("hydra-db: skipping {sublevel}/{key}: {err}"),
            }
        });
        Ok(())
    }

    pub fn entries_where<T: DeserializeOwned>(
        &self,
        sublevel: &str,
        keep: impl Fn(&str, &T) -> bool,
    ) -> Result<Vec<(String, T)>> {
        let mut out = Vec::new();
        self.for_each(sublevel, |key, value| {
            if keep(key, &value) {
                out.push((key.to_string(), value));
            }
        })?;
        Ok(out)
    }

    pub fn raw_entries(&self, sublevel: &str, keep: impl Fn(&[u8]) -> bool) -> Result<RawEntries> {
        let prefix = sublevel_prefix(sublevel);
        self.scan_prefix(prefix.as_bytes(), prefix.len(), keep)
    }

    pub fn raw_entries_of(&self, sublevel: &str, sorted_keys: &[&str]) -> RawEntries {
        let mut out = RawEntries::default();
        for key in sorted_keys {
            if let Some(value) = self.get_raw_in(sublevel, key) {
                out.push(key.as_bytes(), &value);
            }
        }
        out
    }

    pub fn get_raw_in(&self, sublevel: &str, key: &str) -> Option<Vec<u8>> {
        self.get_raw(&sublevel_key(sublevel, key))
    }

    /// The sublevel's entries whose key starts with `key_prefix`.
    pub fn entries_with_prefix<T: DeserializeOwned>(
        &self,
        sublevel: &str,
        key_prefix: &str,
    ) -> Result<Vec<(String, T)>> {
        let prefix = sublevel_prefix(sublevel);
        let mut out = Vec::new();
        self.scan_prefix(
            format!("{prefix}{key_prefix}").as_bytes(),
            prefix.len(),
            |_| true,
        )?
        .drain(|key, value| {
            if let Ok(value) = serde_json::from_slice::<T>(value) {
                out.push((String::from_utf8_lossy(key).into_owned(), value));
            }
        });
        Ok(out)
    }

    /// Every value of a sublevel, in key order.
    pub fn values<T: DeserializeOwned>(&self, sublevel: &str) -> Result<Vec<T>> {
        let mut out = Vec::new();
        self.for_each(sublevel, |_, value| out.push(value))?;
        Ok(out)
    }

    fn scan_prefix(
        &self,
        prefix: &[u8],
        skipped: usize,
        keep: impl Fn(&[u8]) -> bool,
    ) -> Result<RawEntries> {
        let mut db = self.inner.lock().map_err(|_| Error("poisoned".into()))?;
        let mut iter = db.new_iter()?;
        iter.seek(prefix);
        let mut out = RawEntries::default();
        while iter.valid() {
            let Some((key, value)) = iter.current() else {
                break;
            };
            if !key.starts_with(prefix) {
                break;
            }
            let key = &key[skipped..];
            if keep(key) {
                out.push(key, &value);
            }
            if !iter.advance() {
                break;
            }
        }
        Ok(out)
    }

    /// Every top-level and sublevel key, for diagnostics.
    pub fn all_keys(&self) -> Result<Vec<String>> {
        Ok(self
            .scan_prefix(b"", 0, |_| true)?
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(k).into_owned())
            .collect())
    }

    /// Writes a batch: every operation lands at once, or none does.
    pub fn write(&self, batch: Batch) -> Result<()> {
        if batch.keys.is_empty() {
            return Ok(());
        }
        let mut db = self.inner.lock().map_err(|_| Error("poisoned".into()))?;
        for key in &batch.keys {
            self.record_change(key);
        }
        db.write(batch.inner, false)?;
        db.flush()?;
        Ok(())
    }
}

/// Sublevel puts and deletes for [`Db::write`].
#[derive(Default)]
pub struct Batch {
    inner: rusty_leveldb::WriteBatch,
    keys: Vec<String>,
}

impl Batch {
    pub fn put_in<T: Serialize>(&mut self, sublevel: &str, key: &str, value: &T) -> Result<()> {
        self.put_raw_in(sublevel, key, &serde_json::to_vec(value)?);
        Ok(())
    }

    pub fn put_raw_in(&mut self, sublevel: &str, key: &str, json: &[u8]) {
        let key = sublevel_key(sublevel, key);
        self.inner.put(key.as_bytes(), json);
        self.keys.push(key);
    }

    pub fn delete_in(&mut self, sublevel: &str, key: &str) {
        let key = sublevel_key(sublevel, key);
        self.inner.delete(key.as_bytes());
        self.keys.push(key);
    }

    pub fn contains_in(&self, sublevel: &str, key: &str) -> bool {
        self.keys.contains(&sublevel_key(sublevel, key))
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{Batch, Db, SublevelCache, sublevel_key};
    use std::path::{Path, PathBuf};

    fn database(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-db-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(&dir).unwrap();
        let padding = "x".repeat(10_000);
        for game in 0..1_200 {
            db.put_in("games", &format!("{game:04}"), &padding).unwrap();
        }
        db.delete_in("games", "0000").unwrap();
        dir
    }

    fn files(dir: &Path, part: &str) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file() && path.to_string_lossy().contains(part))
            .collect();
        files.sort();
        files
    }

    fn backups(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .unwrap()
            .filter(|entry| entry.as_ref().unwrap().path().is_dir())
            .count()
    }

    fn games(db: &Db) -> usize {
        db.entries::<String>("games").unwrap().len()
    }

    #[test]
    fn every_read_of_a_sublevel_gives_the_same_entries() {
        let dir = std::env::temp_dir().join(format!("hydra-db-reads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(&dir).unwrap();
        let mut expected = Vec::new();
        for index in 0..900_usize {
            let key = format!("{:03}", index * 7 % 900);
            let length = if index % 300 == 0 { 3 << 20 } else { index * 9 };
            let value = format!("{index}{}", "x".repeat(length));
            db.put_in("games", &key, &value).unwrap();
            expected.push((key, value));
        }
        db.put_in("gamesOther", "000", &"other").unwrap();
        db.put_in("game", "000", &"other").unwrap();
        db.put_utf8(&sublevel_key("games", "broken"), "{").unwrap();
        expected.sort();

        assert_eq!(db.entries::<String>("games").unwrap(), expected);
        let mut each = Vec::new();
        db.for_each::<String>("games", |key, value| each.push((key.to_string(), value)))
            .unwrap();
        assert_eq!(each, expected);
        let starts = |key: &str| key.starts_with("12");
        let some: Vec<_> = expected
            .iter()
            .filter(|(key, _)| starts(key))
            .cloned()
            .collect();
        assert_eq!(
            db.entries_with_prefix::<String>("games", "12").unwrap(),
            some
        );
        assert_eq!(
            db.entries_where::<String>("games", |key, _| starts(key))
                .unwrap(),
            some
        );

        let raw = db.raw_entries("games", |_| true).unwrap();
        assert_eq!(raw.len(), expected.len() + 1);
        let keys: Vec<&str> = expected.iter().map(|(key, _)| key.as_str()).collect();
        let picked = db.raw_entries_of("games", &keys);
        for (key, value) in &expected {
            let json = serde_json::to_vec(value).unwrap();
            assert_eq!(raw.get(key), Some(json.as_slice()));
            assert_eq!(picked.get(key), Some(json.as_slice()));
            assert_eq!(db.get_raw_in("games", key).as_ref(), Some(&json));
        }
        assert_eq!(raw.get("broken"), Some(b"{".as_slice()));
        for missing in ["", "0000", "900", "zz"] {
            assert_eq!(raw.get(missing), None);
        }
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn assert_usable_after_reopen(dir: &Path, repaired: bool) -> usize {
        let db = Db::open(dir).unwrap();
        let recovered = games(&db);
        assert_eq!(db.get_in::<String>("games", "0000"), None);
        db.put_in("games", "new", &"added").unwrap();
        drop(db);
        let db = Db::open(dir).unwrap();
        assert_eq!(games(&db), recovered + 1);
        assert_eq!(db.get_in::<String>("games", "new").unwrap(), "added");
        assert_eq!(backups(dir), usize::from(repaired));
        db.remove_backups().unwrap();
        assert_eq!(backups(dir), 0);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
        recovered
    }

    #[test]
    fn a_zeroed_table_keeps_the_other_games() {
        let dir = database("table");
        let tables = files(&dir, ".ldb");
        assert!(tables.len() > 1);
        let size = std::fs::metadata(&tables[0]).unwrap().len() as usize;
        std::fs::write(&tables[0], vec![0; size]).unwrap();
        let recovered = assert_usable_after_reopen(&dir, true);
        assert!(recovered > 0 && recovered < 1_199, "{recovered}");
    }

    #[test]
    fn a_damaged_block_loses_only_its_entries() {
        let dir = database("block");
        let table = &files(&dir, ".ldb")[0];
        let mut bytes = std::fs::read(table).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        std::fs::write(table, bytes).unwrap();
        let recovered = assert_usable_after_reopen(&dir, true);
        assert!((1_190..1_199).contains(&recovered), "{recovered}");
    }

    #[test]
    fn only_backups_older_than_the_limit_expire() {
        let dir = database("expiry");
        let day = 24 * 60 * 60 * 1000;
        let backup = |days: u128| dir.join(format!("damaged-{}", super::now_millis() - days * day));
        let (recent, expired) = (backup(29), backup(31));
        for path in [&recent, &expired] {
            std::fs::create_dir(path).unwrap();
            std::fs::write(path.join("CURRENT"), "x").unwrap();
        }
        let db = Db::open(&dir).unwrap();
        assert!(recent.exists() && !expired.exists());
        assert_eq!(games(&db), 1_199);
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_zeroed_current_file_loses_nothing() {
        let dir = database("current");
        std::fs::write(dir.join("CURRENT"), [0; 16]).unwrap();
        assert_eq!(assert_usable_after_reopen(&dir, true), 1_199);
    }

    #[test]
    fn a_missing_current_file_loses_nothing() {
        let dir = database("missing-current");
        std::fs::remove_file(dir.join("CURRENT")).unwrap();
        assert_eq!(assert_usable_after_reopen(&dir, true), 1_199);
    }

    #[test]
    fn a_small_database_without_its_current_file_is_kept_on_import() {
        let root = std::env::temp_dir().join(format!("hydra-db-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (native, electron) = (root.join("native"), root.join("electron"));
        let db = Db::open(native.join("db")).unwrap();
        db.put_in("games", "mine", &"native").unwrap();
        drop(db);
        drop(Db::open(electron.join("db")).unwrap());
        std::fs::remove_file(native.join("db").join("CURRENT")).unwrap();
        let (db, origin) =
            crate::import::open_or_import(&native, Some(electron.as_path()), "db").unwrap();
        assert_eq!(origin, crate::import::Origin::Existing);
        assert_eq!(games(&db), 1);
        drop(db);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_hole_in_the_log_keeps_the_later_writes() {
        let dir = database("hole");
        let log = files(&dir, ".log").pop().unwrap();
        let mut bytes = std::fs::read(&log).unwrap();
        bytes[40_000..44_000].fill(0);
        std::fs::write(&log, bytes).unwrap();
        let recovered = assert_usable_after_reopen(&dir, false);
        assert!((1_190..1_199).contains(&recovered), "{recovered}");
    }

    #[test]
    fn writes_after_a_torn_log_survive_a_restart() {
        let dir = database("log");
        let log = files(&dir, ".log").pop().unwrap();
        let mut bytes = std::fs::read(&log).unwrap();
        bytes.extend([0; 2_000]);
        std::fs::write(&log, bytes).unwrap();
        assert_eq!(assert_usable_after_reopen(&dir, false), 1_199);
    }

    #[test]
    fn changes_after_a_torn_manifest_survive_a_restart() {
        let dir = database("manifest");
        let manifest = files(&dir, "MANIFEST").pop().unwrap();
        let mut bytes = std::fs::read(&manifest).unwrap();
        bytes.extend([0; 2_000]);
        std::fs::write(&manifest, bytes).unwrap();
        let db = Db::open(&dir).unwrap();
        let padding = "y".repeat(10_000);
        for game in 1_200..2_400 {
            db.put_in("games", &format!("{game:04}"), &padding).unwrap();
        }
        drop(db);
        assert_eq!(assert_usable_after_reopen(&dir, true), 2_399);
    }

    #[test]
    fn a_cache_follows_every_kind_of_write() {
        let dir = std::env::temp_dir().join(format!("hydra-db-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(&dir).unwrap();
        db.put_in("games", "a", &1).unwrap();
        let mut cache = SublevelCache::<i32>::new("games");
        let read = |cache: &mut SublevelCache<i32>| {
            cache
                .refresh(&db, |_, value: i32| (value >= 0).then_some(value))
                .unwrap();
            cache
                .entries()
                .iter()
                .map(|(key, value)| (key.clone(), *value))
                .collect::<Vec<_>>()
        };
        let entry = |key: &str, value: i32| (key.to_string(), value);
        assert_eq!(read(&mut cache), [entry("a", 1)]);
        db.put_in("games", "b", &2).unwrap();
        db.put_in("other", "c", &3).unwrap();
        assert_eq!(read(&mut cache), [entry("a", 1), entry("b", 2)]);
        db.update_in("games", "a", |value| *value = (-1).into())
            .unwrap();
        assert_eq!(read(&mut cache), [entry("b", 2)]);
        let mut batch = Batch::default();
        batch.delete_in("games", "b");
        batch.put_in("games", "d", &4).unwrap();
        db.write(batch).unwrap();
        assert_eq!(read(&mut cache), [entry("d", 4)]);
        for value in 0..200 {
            db.put_in("games", &format!("{value:03}"), &value).unwrap();
        }
        db.delete_in("games", "d").unwrap();
        let entries = read(&mut cache);
        assert_eq!(entries.len(), 200);
        assert_eq!(entries[199], entry("199", 199));
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

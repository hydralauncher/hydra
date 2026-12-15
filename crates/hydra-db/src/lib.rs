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

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusty_leveldb::{DB, LdbIterator, Options};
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
/// One LevelDB, shared by every worker. LevelDB itself is single-writer, so
/// calls are serialized; each is a few microseconds.
pub struct Db {
    inner: Mutex<DB>,
    path: PathBuf,
}

impl Db {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        std::fs::create_dir_all(&path).map_err(|e| Error(format!("{}: {e}", path.display())))?;
        let options = Options {
            create_if_missing: true,
            ..Options::default()
        };
        let mut db = DB::open(&path, options)?;
        compact_if_bloated(&mut db, &path);
        Ok(Db {
            inner: Mutex::new(db),
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn get_raw(&self, key: &str) -> Option<Vec<u8>> {
        let mut db = self.inner.lock().ok()?;
        db.get(key.as_bytes()).map(|bytes| bytes.to_vec())
    }

    fn put_raw(&self, key: &str, value: &[u8]) -> Result<()> {
        let mut db = self.inner.lock().map_err(|_| Error("poisoned".into()))?;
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
        db.put(key.as_bytes(), &serde_json::to_vec(&value)?)?;
        db.flush()?;
        Ok(true)
    }

    /// Every `(key, value)` of a sublevel in key order. Values that aren't
    /// valid JSON for `T` are skipped (logged).
    pub fn entries<T: DeserializeOwned>(&self, sublevel: &str) -> Result<Vec<(String, T)>> {
        let prefix = sublevel_prefix(sublevel);
        let raw = self.scan_prefix(prefix.as_bytes())?;
        let mut out = Vec::with_capacity(raw.len());
        for (key, value) in raw {
            let key = String::from_utf8_lossy(&key[prefix.len()..]).into_owned();
            match serde_json::from_slice::<T>(&value) {
                Ok(value) => out.push((key, value)),
                Err(err) => log::info!("hydra-db: skipping {sublevel}/{key}: {err}"),
            }
        }
        Ok(out)
    }

    /// The sublevel's entries whose key starts with `key_prefix`.
    pub fn entries_with_prefix<T: DeserializeOwned>(
        &self,
        sublevel: &str,
        key_prefix: &str,
    ) -> Result<Vec<(String, T)>> {
        let prefix = sublevel_prefix(sublevel);
        let raw = self.scan_prefix(format!("{prefix}{key_prefix}").as_bytes())?;
        Ok(raw
            .into_iter()
            .filter_map(|(key, value)| {
                let key = String::from_utf8_lossy(&key[prefix.len()..]).into_owned();
                serde_json::from_slice::<T>(&value).ok().map(|v| (key, v))
            })
            .collect())
    }

    /// Every value of a sublevel, in key order.
    pub fn values<T: DeserializeOwned>(&self, sublevel: &str) -> Result<Vec<T>> {
        Ok(self
            .entries(sublevel)?
            .into_iter()
            .map(|(_, v)| v)
            .collect())
    }

    fn scan_prefix(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let mut db = self.inner.lock().map_err(|_| Error("poisoned".into()))?;
        let mut iter = db.new_iter()?;
        iter.seek(prefix);
        let mut out = Vec::new();
        while iter.valid() {
            let Some((key, value)) = iter.current() else {
                break;
            };
            if !key.starts_with(prefix) {
                break;
            }
            out.push((key.to_vec(), value.to_vec()));
            if !iter.advance() {
                break;
            }
        }
        Ok(out)
    }

    /// Every top-level and sublevel key, for diagnostics.
    pub fn all_keys(&self) -> Result<Vec<String>> {
        Ok(self
            .scan_prefix(b"")?
            .into_iter()
            .map(|(k, _)| String::from_utf8_lossy(&k).into_owned())
            .collect())
    }

    /// Writes a batch: every operation lands at once, or none does.
    pub fn write(&self, batch: Batch) -> Result<()> {
        if batch.len == 0 {
            return Ok(());
        }
        let mut db = self.inner.lock().map_err(|_| Error("poisoned".into()))?;
        db.write(batch.inner, false)?;
        db.flush()?;
        Ok(())
    }
}

/// Sublevel puts and deletes for [`Db::write`].
#[derive(Default)]
pub struct Batch {
    inner: rusty_leveldb::WriteBatch,
    len: usize,
}

impl Batch {
    pub fn put_in<T: Serialize>(&mut self, sublevel: &str, key: &str, value: &T) -> Result<()> {
        let bytes = serde_json::to_vec(value)?;
        self.inner
            .put(sublevel_key(sublevel, key).as_bytes(), &bytes);
        self.len += 1;
        Ok(())
    }

    pub fn delete_in(&mut self, sublevel: &str, key: &str) {
        self.inner.delete(sublevel_key(sublevel, key).as_bytes());
        self.len += 1;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

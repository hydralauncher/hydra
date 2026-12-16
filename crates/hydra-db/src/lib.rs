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
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn remove_backups(&self) -> std::io::Result<()> {
        remove_backups(&self.path, |_| true)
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

#[cfg(test)]
mod tests {
    use super::Db;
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
}

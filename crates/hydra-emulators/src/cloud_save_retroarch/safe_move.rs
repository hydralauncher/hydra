//! Copies that are checked by hash, and the battery swap that stages, backs
//! up, replaces and rolls back.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use filetime::FileTime;
use hydra_cloud_save::error::{Error, Result};
use sha2::{Digest, Sha256};

/// SHA-256 of the file's bytes.
pub fn hash_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).map_err(|e| Error::new(e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| Error::new(e.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn io(error: std::io::Error) -> Error {
    Error::new(error.to_string())
}

/// A copy checked by hash; an existing target must already hold the same
/// bytes.
pub fn copy_verified(source: &Path, target: &Path) -> Result<()> {
    if source == target {
        return Ok(());
    }
    let source_hash = hash_file(source)?;
    match fs::symlink_metadata(target) {
        Ok(meta) => {
            if !meta.is_file() || meta.file_type().is_symlink() || hash_file(target)? != source_hash
            {
                return Err("cloud_save_retroarch_target_occupied".into());
            }
        }
        Err(_) => {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(io)?;
            }
            // never over an existing file
            let mut out = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(target)
                .map_err(io)?;
            let mut input = fs::File::open(source).map_err(io)?;
            std::io::copy(&mut input, &mut out).map_err(io)?;
            drop(out);
            if hash_file(target)? != source_hash {
                let _ = fs::remove_file(target);
                return Err("cloud_save_retroarch_copy_failed".into());
            }
        }
    }
    Ok(())
}

/// Copy, check, then remove the source.
pub fn move_verified(source: &Path, target: &Path) -> Result<()> {
    if source == target {
        return Ok(());
    }
    copy_verified(source, target)?;
    if hash_file(source)? != hash_file(target)? {
        return Err("cloud_save_retroarch_source_changed".into());
    }
    fs::remove_file(source).map_err(io)
}

/// What tells whether the same file is still in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    id: (u64, u64),
    accessed: FileTime,
    modified: FileTime,
    #[cfg(unix)]
    mode: u32,
}

fn stamp(meta: &fs::Metadata) -> FileStamp {
    #[cfg(unix)]
    let id = {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino())
    };
    // No stable file index on Windows: the creation time stands in for it
    // (the hash checks still guard the bytes).
    #[cfg(windows)]
    let id = {
        use std::os::windows::fs::MetadataExt;
        (meta.creation_time(), 0)
    };
    #[cfg(not(any(unix, windows)))]
    let id = (0, 0);
    FileStamp {
        id,
        accessed: FileTime::from_last_access_time(meta),
        modified: FileTime::from_last_modification_time(meta),
        #[cfg(unix)]
        mode: {
            use std::os::unix::fs::PermissionsExt;
            meta.permissions().mode()
        },
    }
}

/// A plain file, nothing, or an error.
fn battery_file_stat(path: &Path) -> Result<Option<FileStamp>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => Ok(Some(stamp(&meta))),
        Ok(_) => Err("cloud_save_retroarch_target_occupied".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io(e)),
    }
}

fn assert_directory_safe(directory: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(directory).map_err(io)?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("cloud_save_retroarch_target_occupied".into());
    }
    Ok(())
}

fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

fn assert_unchanged(path: &Path, hash: &str, expected: &FileStamp) -> Result<()> {
    assert_directory_safe(parent(path))?;
    match battery_file_stat(path)? {
        Some(current) if current.id == expected.id && hash_file(path)? == hash => Ok(()),
        _ => Err("cloud_save_retroarch_source_changed".into()),
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Replacement {
    pub source: PathBuf,
    pub target: PathBuf,
    pub hash: String,
}

#[derive(Clone, Debug)]
pub struct BatteryFile {
    pub path: PathBuf,
    pub hash: String,
}

fn base_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn make_temp_dir(root: &Path, prefix: &str) -> Result<PathBuf> {
    for _ in 0..16 {
        let candidate = root.join(format!(
            "{prefix}{}",
            &uuid::Uuid::new_v4().simple().to_string()[..6]
        ));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(io(e)),
        }
    }
    Err("cloud_save_retroarch_archive_unavailable".into())
}

/// Puts the winning battery files in place and archives the others. Every
/// file is checked against its hash before anything moves; originals are
/// backed up under `archive_root`; any failure puts them back. `commit`
/// runs before the old copies are removed. Returns the paths whose cleanup
/// failed.
pub fn replace_battery_files(
    replacements: &[Replacement],
    archive_files: &[BatteryFile],
    active_paths_to_clear: &[PathBuf],
    archive_root: &Path,
    commit: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<PathBuf>> {
    let mut cleanup_failures: Vec<PathBuf> = Vec::new();
    let final_targets: HashSet<&PathBuf> = replacements.iter().map(|r| &r.target).collect();
    let mut known: HashMap<PathBuf, (String, FileStamp)> = HashMap::new();
    let mut known_order: Vec<PathBuf> = Vec::new();
    for (path, hash) in archive_files
        .iter()
        .map(|f| (&f.path, &f.hash))
        .chain(replacements.iter().map(|r| (&r.source, &r.hash)))
    {
        if !path.is_absolute() {
            return Err("cloud_save_retroarch_target_occupied".into());
        }
        assert_directory_safe(parent(path))?;
        let Some(stat) = battery_file_stat(path)? else {
            return Err("cloud_save_retroarch_source_changed".into());
        };
        if hash_file(path)? != *hash {
            return Err("cloud_save_retroarch_source_changed".into());
        }
        if known.insert(path.clone(), (hash.clone(), stat)).is_none() {
            known_order.push(path.clone());
        }
    }
    if final_targets.len() != replacements.len()
        || active_paths_to_clear
            .iter()
            .any(|p| !archive_files.iter().any(|f| &f.path == p))
    {
        return Err("cloud_save_retroarch_target_occupied".into());
    }

    let mut changes: Vec<&Replacement> = Vec::new();
    let mut originals: Vec<(PathBuf, String, FileStamp)> = Vec::new();
    for file in replacements {
        if !file.target.is_absolute() {
            return Err("cloud_save_retroarch_target_occupied".into());
        }
        fs::create_dir_all(parent(&file.target)).map_err(io)?;
        assert_directory_safe(parent(&file.target))?;
        let stat = battery_file_stat(&file.target)?;
        let target_hash = match stat {
            Some(_) => Some(hash_file(&file.target)?),
            None => None,
        };
        if target_hash.as_deref() == Some(file.hash.as_str()) {
            continue;
        }
        if let (Some(stat), Some(target_hash)) = (stat, target_hash) {
            if known.get(&file.target).map(|(h, _)| h) != Some(&target_hash) {
                return Err("cloud_save_retroarch_target_occupied".into());
            }
            originals.retain(|(p, _, _)| *p != file.target);
            originals.push((file.target.clone(), target_hash, stat));
        }
        changes.push(file);
    }
    for path in active_paths_to_clear {
        if final_targets.contains(path) && !changes.iter().any(|c| &c.target == path) {
            continue;
        }
        let (hash, stat) = known[path].clone();
        originals.retain(|(p, _, _)| p != path);
        originals.push((path.clone(), hash, stat));
    }
    if changes.is_empty() && archive_files.is_empty() {
        commit()?;
        return Ok(cleanup_failures);
    }

    if !archive_root.is_absolute() {
        return Err("cloud_save_retroarch_archive_unavailable".into());
    }
    fs::create_dir_all(archive_root).map_err(io)?;
    assert_directory_safe(archive_root)?;
    let operation_root = make_temp_dir(archive_root, "battery-swap-")?;
    let staging_root = operation_root.join("staging");
    let backup_root = operation_root.join("backup");
    let mut staged: HashMap<PathBuf, PathBuf> = HashMap::new();
    let mut backups: HashMap<PathBuf, PathBuf> = HashMap::new();
    // (path, stamp, complete)
    let mut created: Vec<(PathBuf, FileStamp, String, bool)> = Vec::new();

    let attempt = (|| -> Result<()> {
        fs::create_dir(&staging_root).map_err(io)?;
        for (index, file) in changes.iter().enumerate() {
            let staged_path = staging_root.join(format!("{index}-{}", base_name(&file.source)));
            copy_verified(&file.source, &staged_path)?;
            if hash_file(&staged_path)? != file.hash {
                return Err("cloud_save_retroarch_source_changed".into());
            }
            staged.insert(file.target.clone(), staged_path);
        }
        // archive files first, then the originals (a repeated path keeps
        // its first position)
        let mut to_back_up: Vec<(PathBuf, String, FileStamp)> = Vec::new();
        for file in archive_files {
            let (hash, stat) = known[&file.path].clone();
            to_back_up.push((file.path.clone(), hash, stat));
        }
        for (path, hash, stat) in &originals {
            match to_back_up.iter_mut().find(|(p, _, _)| p == path) {
                Some(entry) => *entry = (path.clone(), hash.clone(), *stat),
                None => to_back_up.push((path.clone(), hash.clone(), *stat)),
            }
        }
        fs::create_dir(&backup_root).map_err(io)?;
        for (index, (path, hash, stat)) in to_back_up.iter().enumerate() {
            let backup = backup_root.join(format!("{index}-{}", base_name(path)));
            assert_unchanged(path, hash, stat)?;
            copy_verified(path, &backup)?;
            if hash_file(&backup)? != *hash {
                return Err("cloud_save_retroarch_source_changed".into());
            }
            filetime::set_file_times(&backup, stat.accessed, stat.modified).map_err(io)?;
            backups.insert(path.clone(), backup);
        }
        let manifest = serde_json::json!({
            "version": 1,
            "replacements": replacements,
            "backups": to_back_up
                .iter()
                .map(|(p, _, _)| serde_json::json!({
                    "originalPath": p,
                    "backupPath": backups[p],
                }))
                .collect::<Vec<_>>(),
        });
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(operation_root.join("manifest.json"))
            .and_then(|mut f| f.write_all(manifest.to_string().as_bytes()))
            .map_err(io)?;
        for path in &known_order {
            let (hash, stat) = &known[path];
            assert_unchanged(path, hash, stat)?;
        }
        for (path, hash, stat) in &originals {
            assert_unchanged(path, hash, stat)?;
            fs::remove_file(path).map_err(io)?;
        }
        for file in &changes {
            assert_directory_safe(parent(&file.target))?;
            let source_stat = known[&file.source].1;
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(source_stat.mode);
            }
            let mut handle = options.open(&file.target).map_err(io)?;
            let created_stamp = stamp(&handle.metadata().map_err(io)?);
            created.push((file.target.clone(), created_stamp, file.hash.clone(), false));
            let mut input = fs::File::open(&staged[&file.target]).map_err(io)?;
            std::io::copy(&mut input, &mut handle).map_err(io)?;
            handle.sync_all().map_err(io)?;
            drop(handle);
            filetime::set_file_times(&file.target, source_stat.accessed, source_stat.modified)
                .map_err(io)?;
            if hash_file(&file.target)? != file.hash {
                return Err("cloud_save_retroarch_copy_failed".into());
            }
            if let Some(last) = created.last_mut() {
                last.3 = true;
            }
        }
        commit()
    })();

    let cleanup_staging = |failures: &mut Vec<PathBuf>, backups_made: bool| {
        let path = if backups_made {
            &staging_root
        } else {
            &operation_root
        };
        if path.exists() && fs::remove_dir_all(path).is_err() {
            failures.push(path.clone());
        }
    };

    if let Err(error) = attempt {
        let mut rollback_errors: Vec<String> = Vec::new();
        for (path, created_stamp, hash, complete) in created.iter().rev() {
            let result = (|| -> Result<()> {
                let Some(current) = battery_file_stat(path)? else {
                    return Ok(());
                };
                if current.id != created_stamp.id || (*complete && hash_file(path)? != *hash) {
                    return Err("cloud_save_retroarch_source_changed".into());
                }
                fs::remove_file(path).map_err(io)
            })();
            if let Err(e) = result {
                rollback_errors.push(e.message);
            }
        }
        for (path, hash, stat) in &originals {
            let result = (|| -> Result<()> {
                if battery_file_stat(path)?.is_some() {
                    return assert_unchanged(path, hash, stat);
                }
                assert_directory_safe(parent(path))?;
                let backup = backups
                    .get(path)
                    .ok_or("cloud_save_retroarch_source_changed")?;
                copy_verified(backup, path)?;
                filetime::set_file_times(path, stat.accessed, stat.modified).map_err(io)
            })();
            if let Err(e) = result {
                rollback_errors.push(e.message);
            }
        }
        if !rollback_errors.is_empty() {
            log::error!(
                "[Cloud Save] RetroArch battery rollback failed: {} ({})",
                error.message,
                rollback_errors.join(", ")
            );
            return Err("cloud_save_retroarch_battery_rollback_failed".into());
        }
        cleanup_staging(&mut cleanup_failures, !backups.is_empty());
        return Err(error);
    }

    for path in &known_order {
        if final_targets.contains(path) || active_paths_to_clear.contains(path) {
            continue;
        }
        let (hash, stat) = &known[path];
        let result = (|| -> Result<()> {
            if battery_file_stat(path)?.is_none() {
                return Ok(());
            }
            assert_unchanged(path, hash, stat)?;
            fs::remove_file(path).map_err(io)
        })();
        if result.is_err() {
            cleanup_failures.push(path.clone());
        }
    }
    cleanup_staging(&mut cleanup_failures, !backups.is_empty());
    Ok(cleanup_failures)
}

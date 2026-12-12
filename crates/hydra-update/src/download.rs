//! The download: into `<updater>/pending/temp-<name>`, hashed as it comes,
//! checked against the info file's size and sha512, then renamed;
//! `update-info.json` remembers it so a finished download is reused instead
//! of fetched again.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::Release;
use crate::verify::{self, Hasher};

/// A small file from the feed (the update info and its signature).
pub fn fetch(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>, String> {
    let response = client
        .get(url)
        .header("Cache-Control", "no-cache")
        .send()
        .map_err(|e| format!("{url}: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("{url}: HTTP {}", response.status().as_u16()));
    }
    let bytes = response.bytes().map_err(|e| format!("{url}: {e}"))?;
    // the info files are a few hundred bytes; refuse anything absurd
    if bytes.len() > 1 << 20 {
        return Err(format!("{url}: {} bytes is too large", bytes.len()));
    }
    Ok(bytes.to_vec())
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct CachedInfo {
    file_name: String,
    sha512: String,
    #[serde(default)]
    version: String,
}

pub fn pending_dir(updater_dir: &Path) -> PathBuf {
    updater_dir.join("pending")
}

/// The finished download of this release, when the cache has it and its
/// bytes still match.
fn cached(dir: &Path, release: &Release) -> Option<PathBuf> {
    let info: CachedInfo =
        serde_json::from_slice(&std::fs::read(dir.join("update-info.json")).ok()?).ok()?;
    if info.file_name != release.file_name || info.sha512 != release.file.sha512 {
        return None;
    }
    let path = dir.join(&release.file_name);
    let actual = verify::sha512_file(&path).ok()?;
    verify::same_sha512(&actual, &release.file.sha512).then_some(path)
}

fn clear(dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let _ = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
        }
    }
}

/// Downloads `release` (or finds it in the cache). `progress` gets
/// (bytes so far, total when known). Setting `cancel` stops it.
pub fn download(
    client: &reqwest::blocking::Client,
    release: &Release,
    updater_dir: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let dir = pending_dir(updater_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if let Some(path) = cached(&dir, release) {
        log::info!(
            "Update has already been downloaded to {} (version {})",
            path.display(),
            release.version()
        );
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        progress(size, Some(size));
        return Ok(path);
    }
    // a different version (or a broken one) is in the cache: start over
    clear(&dir);
    log::info!(
        "Downloading update from {} (version {})",
        release.url,
        release.version()
    );
    let mut response = client
        .get(&release.url)
        .send()
        .map_err(|e| format!("{}: {e}", release.url))?;
    if !response.status().is_success() {
        return Err(format!(
            "{}: HTTP {}",
            release.url,
            response.status().as_u16()
        ));
    }
    let total = response.content_length().or(release.file.size);
    let temp = dir.join(format!("temp-{}", release.file_name));
    let result = (|| {
        let mut file =
            std::fs::File::create(&temp).map_err(|e| format!("{}: {e}", temp.display()))?;
        let mut hasher = Hasher::default();
        let mut buf = vec![0u8; 1 << 16];
        let mut transferred = 0u64;
        progress(0, total);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".to_string());
            }
            let n = response
                .read(&mut buf)
                .map_err(|e| format!("{}: {e}", release.url))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("{}: {e}", temp.display()))?;
            hasher.update(&buf[..n]);
            transferred += n as u64;
            progress(transferred, total);
        }
        file.sync_all()
            .map_err(|e| format!("{}: {e}", temp.display()))?;
        drop(file);
        if let Some(size) = release.file.size
            && size != transferred
        {
            return Err(format!(
                "size mismatch: expected {size} bytes, got {transferred}"
            ));
        }
        let actual = hasher.finish_base64();
        if !verify::same_sha512(&actual, &release.file.sha512) {
            return Err(format!(
                "sha512 checksum mismatch, expected {}, got {actual}",
                release.file.sha512
            ));
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    let path = dir.join(&release.file_name);
    std::fs::rename(&temp, &path).map_err(|e| format!("{}: {e}", path.display()))?;
    let info = CachedInfo {
        file_name: release.file_name.clone(),
        sha512: release.file.sha512.clone(),
        version: release.version().to_string(),
    };
    let _ = std::fs::write(
        dir.join("update-info.json"),
        serde_json::to_vec(&info).unwrap_or_default(),
    );
    log::info!("New version {} has been downloaded", release.version());
    Ok(path)
}

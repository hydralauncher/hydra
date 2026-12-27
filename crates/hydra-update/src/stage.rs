//! Getting a verified download ready to install: the Windows zip unpacked
//! into `<updater>/staged/<version>` (checked to hold the app's executable),
//! the macOS zip too (its app's code signature checked), an AppImage made
//! executable, an installer kept as it is. `staged.json`
//! says what is waiting for the next quit or restart.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Release, Target};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// An unpacked app folder (Windows zip)
    Folder,
    /// A whole AppImage
    AppImage,
    /// An unpacked macOS app bundle
    Bundle,
    /// An NSIS-style installer run with `--updated` (electron-builder's)
    Installer,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    pub version: String,
    pub kind: Kind,
    /// The unpacked folder or bundle, the AppImage or the installer.
    pub path: PathBuf,
}

fn record(updater_dir: &Path) -> PathBuf {
    updater_dir.join("staged.json")
}

pub fn read(updater_dir: &Path) -> Option<Staged> {
    let staged: Staged = serde_json::from_slice(&std::fs::read(record(updater_dir)).ok()?).ok()?;
    staged.path.exists().then_some(staged)
}

/// Forgets every download and staged folder (after an install, or when the
/// app already runs that version).
pub fn clear(updater_dir: &Path) {
    let _ = std::fs::remove_file(record(updater_dir));
    let _ = std::fs::remove_dir_all(updater_dir.join("staged"));
    let _ = std::fs::remove_dir_all(crate::download::pending_dir(updater_dir));
}

fn is_zip(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Unpacks `zip` into `dest` (entries that would leave it are refused).
pub fn unzip(zip: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip).map_err(|e| format!("{}: {e}", zip.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("invalid zip: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("invalid zip: {e}"))?;
        let Some(name) = entry.enclosed_name() else {
            return Err(format!(
                "unsafe path in the zip: {}",
                String::from_utf8_lossy(entry.name_raw())
            ));
        };
        // nothing Hydra ships is a link; written as a file it would be broken
        if entry.is_symlink() {
            return Err(format!("a link in the zip: {}", name.display()));
        }
        let out = dest.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut writer =
            std::fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        std::io::copy(&mut entry, &mut writer).map_err(|e| format!("{}: {e}", out.display()))?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o777));
        }
    }
    Ok(())
}

/// The folder in `dir` that holds `exe_name`: `dir` itself, or its only
/// subfolder (a zip of the build folder).
pub(crate) fn app_root(dir: &Path, exe_name: &str) -> Option<PathBuf> {
    if dir.join(exe_name).is_file() {
        return Some(dir.to_path_buf());
    }
    let entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    match entries.as_slice() {
        [only] if only.path().is_dir() && only.path().join(exe_name).is_file() => Some(only.path()),
        _ => None,
    }
}

/// Unpacks `zip` into `<updater>/staged/<version>`, replacing what is there.
fn unpack(updater_dir: &Path, version: &str, zip: &Path) -> Result<PathBuf, String> {
    let root = updater_dir.join("staged");
    let partial = root.join(format!("{version}.partial"));
    let done = root.join(version);
    let _ = std::fs::remove_dir_all(&partial);
    let _ = std::fs::remove_dir_all(&done);
    std::fs::create_dir_all(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    if let Err(e) = unzip(zip, &partial) {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    std::fs::rename(&partial, &done).map_err(|e| format!("{}: {e}", done.display()))?;
    Ok(done)
}

/// The app bundle in an unpacked macOS release, once it may replace
/// `installed`.
#[cfg(target_os = "macos")]
fn verified_bundle(
    dir: &Path,
    exe_name: &str,
    installed: &Path,
    version: &str,
) -> Result<PathBuf, String> {
    let entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .collect();
    let app = match entries.as_slice() {
        [only]
            if only.extension().is_some_and(|e| e == "app")
                && only.join("Contents/MacOS").join(exe_name).is_file() =>
        {
            only.clone()
        }
        _ => return Err(format!("the update has no app with {exe_name}")),
    };
    crate::bundle::verify(&app, installed, version)?;
    Ok(app)
}

#[cfg(not(target_os = "macos"))]
fn verified_bundle(_: &Path, _: &str, _: &Path, _: &str) -> Result<PathBuf, String> {
    Err("app bundles install on macOS only".into())
}

#[cfg(unix)]
pub(crate) fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(not(unix))]
pub(crate) fn make_executable(_: &Path) -> Result<(), String> {
    Ok(())
}

/// Stages the verified `downloaded` file for `target`.
pub fn stage(
    updater_dir: &Path,
    release: &Release,
    downloaded: &Path,
    target: &Target,
) -> Result<Staged, String> {
    let version = release.version().to_string();
    let staged = match target {
        Target::Folder { exe_name, .. } if is_zip(downloaded) => {
            let done = unpack(updater_dir, &version, downloaded)?;
            let Some(app) = app_root(&done, exe_name) else {
                let _ = std::fs::remove_dir_all(&done);
                return Err(format!("the update has no {exe_name}"));
            };
            Staged {
                version,
                kind: Kind::Folder,
                path: app,
            }
        }
        Target::Folder { .. } => Staged {
            version,
            kind: Kind::Installer,
            path: downloaded.to_path_buf(),
        },
        Target::AppImage { .. } => {
            make_executable(downloaded)?;
            Staged {
                version,
                kind: Kind::AppImage,
                path: downloaded.to_path_buf(),
            }
        }
        Target::Bundle { path, exe_name } => {
            let done = unpack(updater_dir, &version, downloaded)?;
            let app = verified_bundle(&done, exe_name, path, &version).inspect_err(|_| {
                let _ = std::fs::remove_dir_all(&done);
            })?;
            Staged {
                version,
                kind: Kind::Bundle,
                path: app,
            }
        }
        Target::Manual { reason } => return Err(format!("can't install here: {reason}")),
    };
    std::fs::create_dir_all(updater_dir).map_err(|e| format!("{}: {e}", updater_dir.display()))?;
    std::fs::write(
        record(updater_dir),
        serde_json::to_vec(&staged).unwrap_or_default(),
    )
    .map_err(|e| format!("staged.json: {e}"))?;
    log::info!(
        "Update {} staged at {}",
        staged.version,
        staged.path.display()
    );
    Ok(staged)
}

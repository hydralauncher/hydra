//! The plugin updates itself, without the launcher on the desktop.
//!
//! A release leaves `decky/latest/update.json` in the builds bucket: which
//! version is out and its zip's hash, signed with the key the launcher's
//! releases are signed with (tools/release/decky_manifest.py). `update-fetch`
//! downloads a newer release into the state folder; `update-install` puts its
//! files over the plugin's. The panel asks for each while nothing runs, then
//! has Decky load the plugin again.
//!
//! Decky gives the plugin's folder and its `plugin.json` to root, and the rest
//! to the player's user, whom the plugin runs as. So files are replaced inside
//! [`FOLDERS`] only. `main.py` stays as it is too: Decky watches it, and would
//! load the plugin in the middle of an update. A release that changes one of
//! those files is left to the launcher, which installs the whole folder.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use hydra_update::releases::Signed;
use hydra_update::{Config, Release, download, manifest, stage, verify};
use serde_json::{Value, json};

use crate::{Res, fail};

const RELEASES_URL: &str = "https://builds.hydralauncher.gg/decky";
/// What the signed manifest is about: the same key signs the launcher's.
const PRODUCT: &str = "decky-plugin";
const ZIP: &str = "Hydra.zip";
/// The zip's one folder.
const ZIP_FOLDER: &str = "Hydra";
/// The plugin's folders whose files it may replace.
const FOLDERS: &[&str] = &["bin", "dist", "py_modules"];
const PACKAGE: &str = "package.json";
/// The length of every release's `package.json`, spaces included (the release
/// workflow writes it): one disk sector. Decky doesn't load a plugin whose
/// `package.json` is cut short, and this one is written in place. Neither its
/// size nor a second sector can be lost on the way then. Should it break even
/// so, the launcher installs the plugin again (`hydra_core::decky`).
const PACKAGE_BYTES: usize = 512;
/// Says nothing the plugin runs on.
const LICENSE: &str = "LICENSE";
const NEW_SUFFIX: &str = ".new";

fn answer(update: &str) -> Value {
    json!({ "update": update })
}

/// Where the releases are: another place only for a test.
fn releases_url() -> String {
    hydra_core::config::runtime_or("HYDRA_DECKY_RELEASES_URL", RELEASES_URL)
}

fn folder(state_dir: &Path) -> PathBuf {
    state_dir.join("update")
}

/// The plugin's folder, which Decky names.
fn plugin_dir() -> Result<PathBuf, String> {
    std::env::var_os("DECKY_PLUGIN_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "DECKY_PLUGIN_DIR isn't set".to_string())
}

/// The version Decky loaded, or nothing when it didn't say.
fn loaded_version() -> String {
    std::env::var("HYDRA_DECKY_VERSION").unwrap_or_default()
}

/// The version to update from: the one on the disk. The one Decky loaded
/// stands in for it when it can't be read, so that the update repairs it.
fn current_version(plugin: &Path) -> Result<String, String> {
    installed_version(plugin).or_else(|error| {
        log::warn!("{error}");
        Some(loaded_version())
            .filter(|loaded| !loaded.is_empty())
            .ok_or(error)
    })
}

/// The version of the files on the disk. The one Decky loaded can be older.
fn installed_version(plugin: &Path) -> Result<String, String> {
    let path = plugin.join(PACKAGE);
    let text = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let package: Value =
        serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    match package.get("version").and_then(Value::as_str) {
        Some(version) => Ok(version.to_string()),
        None => Err(format!("{}: no version", path.display())),
    }
}

/// The release `update.json` offers, once its signature checks out.
fn open(update: &[u8], key: &[u8]) -> Result<Release, String> {
    let signed: Signed =
        serde_json::from_slice(update).map_err(|e| format!("invalid update.json: {e}"))?;
    verify::check_signature(signed.manifest.as_bytes(), &signed.signature, key)?;
    let manifest: Value = serde_json::from_str(&signed.manifest)
        .map_err(|e| format!("invalid plugin manifest: {e}"))?;
    let text = |name: &str| manifest.get(name).and_then(Value::as_str);
    if text("product") != Some(PRODUCT) {
        return Err("the manifest isn't the plugin's".to_string());
    }
    let (Some(version), Some(sha512)) = (text("version"), text("sha512")) else {
        return Err("the plugin manifest lacks its version or hash".to_string());
    };
    if manifest::version(version).is_none() {
        return Err(format!("invalid plugin version {version:?}"));
    }
    let url = format!("{}/releases/{version}/{ZIP}", releases_url());
    Ok(Release {
        info: manifest::UpdateInfo {
            version: version.to_string(),
            ..Default::default()
        },
        file: manifest::FileInfo {
            url: url.clone(),
            sha512: sha512.to_string(),
            size: manifest.get("size").and_then(Value::as_u64),
        },
        url,
        file_name: ZIP.to_string(),
    })
}

/// The release's zip in `folder`: downloaded, or there already with the right
/// hash.
fn zip_of(release: &Release, folder: &Path) -> Result<PathBuf, String> {
    download::download(
        &hydra_update::client(),
        release,
        folder,
        &mut |_, _| {},
        &AtomicBool::new(false),
    )
}

/// `{ "update": "none" | "ready" | "installed" }`: `ready` is downloaded and
/// waits for [`install`], `installed` is on the disk and waits for Decky to
/// load it.
pub fn fetch(state_dir: &Path) -> Res<Value> {
    start(state_dir);
    match try_fetch(state_dir) {
        Ok(update) => Ok(answer(update)),
        Err(error) => fail("update_failed", error),
    }
}

fn try_fetch(state_dir: &Path) -> Result<&'static str, String> {
    let installed = current_version(&plugin_dir()?)?;
    let loaded = loaded_version();
    if !loaded.is_empty() && loaded != installed {
        return Ok("installed");
    }
    // only main's builds have it: a pull request's build stays what it is
    let Some(key) = Config::from_env()?.public_key else {
        return Ok("none");
    };
    let update = download::fetch(
        &hydra_update::client(),
        &format!("{}/latest/update.json", releases_url()),
    )?;
    let release = open(&update, &key)?;
    let folder = folder(state_dir);
    if !manifest::is_newer(release.version(), &installed) {
        let _ = std::fs::remove_dir_all(&folder);
        return Ok("none");
    }
    zip_of(&release, &folder)?;
    let path = folder.join("update.json");
    std::fs::write(&path, &update).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok("ready")
}

/// Installs what [`fetch`] downloaded.
pub fn install(state_dir: &Path) -> Res<Value> {
    start(state_dir);
    match try_install(state_dir) {
        Ok(()) => Ok(answer("installed")),
        Err(error) => fail("update_failed", error),
    }
}

fn try_install(state_dir: &Path) -> Result<(), String> {
    let folder = folder(state_dir);
    let path = folder.join("update.json");
    let update = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let key = Config::from_env()?
        .public_key
        .ok_or_else(|| "this build has no update key".to_string())?;
    let release = open(&update, &key)?;
    let plugin = plugin_dir()?;
    let installed = current_version(&plugin)?;
    if manifest::is_newer(release.version(), &installed) {
        let zip = zip_of(&release, &folder)?;
        let unpacked = folder.join("unpacked");
        let _ = std::fs::remove_dir_all(&unpacked);
        stage::unzip(&zip, &unpacked)?;
        replace(&unpacked.join(ZIP_FOLDER), &plugin)?;
        log::info!("updated from {installed} to {}", release.version());
    }
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

fn start(state_dir: &Path) {
    hydra_core::logger::init(&state_dir.join("logs"));
    hydra_store::init_tls();
}

fn error_at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |error| format!("{}: {error}", path.display())
}

/// Every file under `dir`, as its path from `root`.
fn files_in(dir: &Path, root: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(error_at(dir))? {
        let path = entry.map_err(error_at(dir))?.path();
        if path.is_dir() {
            files_in(&path, root, found)?;
        } else if let Ok(name) = path.strip_prefix(root) {
            found.push(name.to_path_buf());
        }
    }
    Ok(())
}

fn beside(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(NEW_SUFFIX);
    PathBuf::from(name)
}

fn put_beside(source: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(error_at(parent))?;
    }
    let new = beside(target);
    std::fs::copy(source, &new).map_err(error_at(&new))?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(&new)
        .and_then(|file| file.sync_all())
        .map_err(error_at(&new))
}

/// Puts the release's files over the plugin's. Nothing changes unless all of
/// them can be written; the version changes last, so an update cut short is
/// done again.
fn replace(release: &Path, plugin: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(release).map_err(error_at(release))? {
        let entry = entry.map_err(error_at(release))?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() && FOLDERS.contains(&name.as_ref()) {
            files_in(&path, release, &mut files)?;
        } else if name != PACKAGE && name != LICENSE {
            let same = path.is_file()
                && std::fs::read(&path).map_err(error_at(&path))?
                    == std::fs::read(plugin.join(name.as_ref())).unwrap_or_default();
            if !same {
                return Err(format!(
                    "{name} changed: the launcher installs this release"
                ));
            }
        }
    }
    let package = std::fs::read(release.join(PACKAGE)).map_err(error_at(release))?;
    let old = std::fs::metadata(plugin.join(PACKAGE)).map_err(error_at(plugin))?;
    if package.len() != PACKAGE_BYTES || old.len() != PACKAGE_BYTES as u64 {
        return Err(format!(
            "{PACKAGE} isn't {PACKAGE_BYTES} bytes: the launcher installs this release"
        ));
    }

    let written = files
        .iter()
        .try_for_each(|file| put_beside(&release.join(file), &plugin.join(file)));
    if let Err(error) = written {
        for file in &files {
            let _ = std::fs::remove_file(beside(&plugin.join(file)));
        }
        return Err(error);
    }
    for file in &files {
        let target = plugin.join(file);
        std::fs::rename(beside(&target), &target).map_err(error_at(&target))?;
    }
    // the new version must not reach the disk before its files
    for folder in files.iter().filter_map(|file| file.parent()) {
        sync_folder(&plugin.join(folder))?;
    }
    overwrite(&plugin.join(PACKAGE), &package)
}

#[cfg(unix)]
fn sync_folder(folder: &Path) -> Result<(), String> {
    std::fs::File::open(folder)
        .and_then(|folder| folder.sync_all())
        .map_err(error_at(folder))
}

#[cfg(not(unix))]
fn sync_folder(_: &Path) -> Result<(), String> {
    Ok(())
}

/// Writes over a file whose folder is root's, so nothing can be renamed to it
/// ([`PACKAGE_BYTES`]).
fn overwrite(path: &Path, text: &[u8]) -> Result<(), String> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|mut file| {
            file.write_all(text)?;
            file.sync_all()
        })
        .map_err(error_at(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tools/release/decky_manifest.py`, with a key made for this test.
    const UPDATE: &str = r#"{"manifest": "{\"product\": \"decky-plugin\", \"version\": \"1.2.3\", \"size\": 9, \"sha512\": \"oLXgh7WtWAzq1W4ucbo9e9jeycBfNe/xZEfi/U2lppVb0sFISNWEjP4Bjb2LLUQKb10/IlEXhWLPPbhesvcA9A==\"}", "signature": "FiUfWZi8xDfamFaces5twiMIJa4Fde3F7AmvJOHc1SkAospoOwbeQv1QGjTEIva9j6CldTz2SK2saLOcR1SkBA=="}"#;
    const KEY: &str = "1klq6l3umtD9vBbxEjyJJcevnaw2spwfTbKSfih6S9A=";

    fn package(version: &str) -> String {
        let text = format!("{{\"version\":\"{version}\"}}");
        format!("{text:<width$}\n", width = PACKAGE_BYTES - 1)
    }

    struct Folders {
        root: PathBuf,
    }

    impl Folders {
        fn new(name: &str) -> Folders {
            let root =
                std::env::temp_dir().join(format!("hydra-decky-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let folders = Folders { root };
            for (folder, version) in [("old", "1.2.0"), ("new", "1.10.0")] {
                folders.write(folder, "main.py", "shim");
                folders.write(folder, "plugin.json", "{}");
                folders.write(folder, "LICENSE", version);
                folders.write(folder, "bin/hydra-decky", version);
                folders.write(folder, "dist/index.js", version);
                folders.write(folder, "py_modules/hydra_plugin.py", version);
            }
            folders.write("old", PACKAGE, &package("1.2.0"));
            folders.write("new", PACKAGE, &package("1.10.0"));
            folders
        }

        fn write(&self, folder: &str, file: &str, text: &str) {
            let path = self.root.join(folder).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn old(&self, file: &str) -> String {
            std::fs::read_to_string(self.root.join("old").join(file)).unwrap()
        }

        fn update(&self) -> Result<(), String> {
            replace(&self.root.join("new"), &self.root.join("old"))
        }

        fn leftovers(&self) -> bool {
            let mut files = Vec::new();
            files_in(&self.root, &self.root, &mut files).unwrap();
            files
                .iter()
                .any(|file| file.to_string_lossy().ends_with(NEW_SUFFIX))
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn an_update_replaces_the_folders_and_the_version() {
        let folders = Folders::new("replaces");
        folders.write("new", "dist/assets/added.svg", "added");
        folders.update().unwrap();
        for file in [
            "bin/hydra-decky",
            "dist/index.js",
            "py_modules/hydra_plugin.py",
        ] {
            assert_eq!(folders.old(file), "1.10.0", "{file}");
        }
        assert_eq!(folders.old("dist/assets/added.svg"), "added");
        let installed = installed_version(&folders.root.join("old"));
        assert_eq!(installed.as_deref(), Ok("1.10.0"));
        assert!(!folders.leftovers());
    }

    #[test]
    fn a_release_that_changes_a_file_of_decky_is_refused_whole() {
        for file in ["main.py", "plugin.json", "added.txt", "added/file.txt"] {
            let folders = Folders::new("refused");
            folders.write("new", file, "changed");
            assert!(folders.update().is_err(), "{file}");
            assert_eq!(folders.old("dist/index.js"), "1.2.0", "{file}");
            assert!(folders.old(PACKAGE).contains("1.2.0") && !folders.leftovers());
        }
    }

    #[test]
    fn a_file_that_cannot_be_written_changes_nothing() {
        let folders = Folders::new("blocked");
        std::fs::create_dir_all(folders.root.join("old/dist/index.js.new")).unwrap();
        assert!(folders.update().is_err());
        for file in [
            "bin/hydra-decky",
            "dist/index.js",
            "py_modules/hydra_plugin.py",
        ] {
            assert_eq!(folders.old(file), "1.2.0", "{file}");
        }
        assert!(folders.old(PACKAGE).contains("1.2.0"));
    }

    #[test]
    fn a_package_json_of_another_length_is_refused_whole() {
        for folder in ["old", "new"] {
            let folders = Folders::new("length");
            folders.write(folder, PACKAGE, "{\"version\":\"1.2.0\"}");
            assert!(folders.update().is_err(), "{folder}");
            assert_eq!(folders.old("dist/index.js"), "1.2.0", "{folder}");
            assert!(folders.old(PACKAGE).contains("1.2.0") && !folders.leftovers());
        }
    }

    #[test]
    fn an_update_repairs_a_broken_package_json() {
        let folders = Folders::new("repairs");
        folders.write("old", PACKAGE, &" ".repeat(PACKAGE_BYTES));
        assert!(installed_version(&folders.root.join("old")).is_err());
        folders.update().unwrap();
        let installed = installed_version(&folders.root.join("old"));
        assert_eq!(installed.as_deref(), Ok("1.10.0"));
    }

    #[test]
    fn only_a_signed_plugin_manifest_is_a_release() {
        let key = verify::public_key(KEY).unwrap().unwrap();
        let release = open(UPDATE.as_bytes(), &key).unwrap();
        assert_eq!(release.version(), "1.2.3");
        assert_eq!(release.url, format!("{RELEASES_URL}/releases/1.2.3/{ZIP}"));

        let changed = UPDATE.replace("1.2.3", "9.9.9");
        assert!(open(changed.as_bytes(), &key).is_err());
        let mut other = key.clone();
        other[0] ^= 1;
        assert!(open(UPDATE.as_bytes(), &other).is_err());
    }
}

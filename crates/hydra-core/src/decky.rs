//! The Hydra plugin for Decky Loader (Linux / Steam Deck): its state, its
//! install and its updates. The plugin lives in
//! `~/homebrew/plugins/Hydra`; its `package.json` version is compared with
//! `GET /decky/release`'s, and an install downloads the release's zip,
//! extracts it with 7-Zip and copies its `Hydra` folder in place (through a
//! privileged command when the plugins folder isn't writable).
//!
//! The network, 7-Zip and the privileged command go through [`Host`], so the
//! tests run on fixture folders with a fake host.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;

/// `GET /decky/release`
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub download_url: String,
}

impl Release {
    pub fn from_value(v: &Value) -> Option<Release> {
        Some(Release {
            version: json_text(v.get("version")?)?,
            download_url: v.get("downloadUrl")?.as_str()?.to_string(),
        })
    }
}

/// What DeckyPlugin needs from the outside.
pub trait Host {
    /// `GET /decky/release` (no auth)
    fn release(&self) -> Result<Release, String>;
    /// Downloads `url` into the file `to`.
    fn download(&self, url: &str, to: &Path) -> Result<(), String>;
    /// Extracts `archive` into `output` with 7-Zip.
    fn extract(&self, archive: &Path, output: &Path) -> Result<(), String>;
    /// Runs the command as root, after the system's password prompt.
    fn run_privileged(&self, command: &str) -> Result<(), String>;
    /// The system's temporary folder.
    fn temp_dir(&self) -> PathBuf;
    /// The current user's name.
    fn username(&self) -> String;
}

/// The installed plugin's state ([`DeckyPlugin::plugin_info`]).
#[derive(Clone, Debug, PartialEq)]
pub struct PluginInfo {
    pub installed: bool,
    pub version: Option<String>,
    pub path: PathBuf,
    pub outdated: bool,
    pub expected_version: Option<String>,
}

/// What [`DeckyPlugin::check_plugin_version`] found or did.
#[derive(Clone, Debug, PartialEq)]
pub struct VersionCheck {
    pub exists: bool,
    pub outdated: bool,
    pub current_version: Option<String>,
    pub expected_version: String,
}

/// What [`DeckyPlugin::install`] did.
#[derive(Clone, Debug, PartialEq)]
pub struct InstallResult {
    pub success: bool,
    pub path: PathBuf,
    pub current_version: Option<String>,
    pub expected_version: String,
    pub error: Option<String>,
}

/// A JSON value as text: strings as they are, numbers and booleans as
/// written.
fn json_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Whether the current user may write to `path`.
fn writable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: a valid NUL-terminated path
        unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path).is_ok_and(|m| !m.permissions().readonly())
    }
}

/// Copies a folder and everything in it.
fn copy_dir(source: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let to = target.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else if kind.is_symlink() {
            let link = std::fs::read_link(entry.path())?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link, &to)?;
            #[cfg(not(unix))]
            {
                let _ = link;
                std::fs::copy(entry.path(), &to)?;
            }
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

/// A shell argument in double quotes, with the characters a double-quoted
/// string expands escaped.
fn quoted(path: &Path) -> String {
    let mut out = String::from("\"");
    for c in path.to_string_lossy().chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

pub struct DeckyPlugin<H: Host> {
    host: H,
    /// `~/homebrew/plugins`
    plugins: PathBuf,
    /// The first `GET /decky/release` answer, kept for the session.
    release: Mutex<Option<Release>>,
}

impl<H: Host> DeckyPlugin<H> {
    /// The plugin under `home` (the user's home folder).
    pub fn new(host: H, home: &Path) -> Self {
        DeckyPlugin {
            host,
            plugins: home.join("homebrew").join("plugins"),
            release: Mutex::new(None),
        }
    }

    /// `~/homebrew/plugins/Hydra`
    pub fn plugin_path(&self) -> PathBuf {
        self.plugins.join("Hydra")
    }

    fn package_json(&self) -> PathBuf {
        self.plugin_path().join("package.json")
    }

    /// Whether Decky Loader's `~/homebrew` exists.
    pub fn homebrew_exists(&self) -> bool {
        self.plugins.parent().is_some_and(Path::exists)
    }

    /// `GET /decky/release`, cached for the session.
    fn release_info(&self) -> Result<Release, String> {
        if let Some(release) = self.release.lock().ok().and_then(|r| r.clone()) {
            return Ok(release);
        }
        let release = self.host.release().inspect_err(|e| {
            log::error!("Failed to fetch Decky release info: {e}");
        })?;
        if let Ok(mut slot) = self.release.lock() {
            *slot = Some(release.clone());
        }
        Ok(release)
    }

    /// The installed `package.json`'s version (Err when it can't be read
    /// or parsed).
    fn installed_version(&self) -> Result<Option<String>, String> {
        let text = std::fs::read_to_string(self.package_json()).map_err(|e| e.to_string())?;
        let json: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(json.get("version").and_then(json_text))
    }

    /// The version to compare with the release's: None when `package.json` is
    /// broken. Decky doesn't load such a plugin, so it can't repair itself:
    /// it counts as outdated, and is installed again.
    fn version_to_compare(&self) -> Option<String> {
        self.installed_version().unwrap_or_else(|e| {
            log::error!("The Hydra Decky plugin's package.json is broken: {e}");
            None
        })
    }

    /// The installed plugin's state (the release is asked again each time).
    pub fn plugin_info(&self) -> PluginInfo {
        let path = self.plugin_path();
        let expected_version = match self.host.release() {
            Ok(release) => Some(release.version),
            Err(e) => {
                log::error!("Failed to fetch Decky release info: {e}");
                None
            }
        };
        let missing = PluginInfo {
            installed: false,
            version: None,
            path: path.clone(),
            outdated: true,
            expected_version: expected_version.clone(),
        };
        if !path.exists() {
            log::info!("Hydra Decky plugin not installed");
            return missing;
        }
        if !self.package_json().exists() {
            log::info!("Hydra Decky plugin package.json not found");
            return missing;
        }
        match self.installed_version() {
            Ok(version) => {
                let outdated = expected_version
                    .as_ref()
                    .is_some_and(|expected| version.as_ref() != Some(expected));
                log::info!(
                    "Hydra Decky plugin installed, version: {}, expected: {}, outdated: {outdated}",
                    version.as_deref().unwrap_or("undefined"),
                    expected_version.as_deref().unwrap_or("null")
                );
                PluginInfo {
                    installed: true,
                    version,
                    path,
                    outdated,
                    expected_version,
                }
            }
            Err(e) => {
                log::error!("Failed to get plugin info: {e}");
                PluginInfo {
                    expected_version: None,
                    ..missing
                }
            }
        }
    }

    /// The install needs root: the plugins folder (else its parent) isn't
    /// writable, or neither exists.
    fn needs_sudo(&self) -> bool {
        if self.plugins.exists() {
            return !writable(&self.plugins);
        }
        match self.plugins.parent() {
            Some(parent) if parent.exists() => !writable(parent),
            _ => true,
        }
    }

    fn install_with_sudo(&self, extract_path: &Path) -> Result<(), String> {
        log::info!("Installing plugin with sudo...");
        let source = extract_path.join("Hydra");
        let (plugins, plugin) = (quoted(&self.plugins), quoted(&self.plugin_path()));
        let command = format!(
            "mkdir -p {plugins} && rm -rf {plugin} && cp -r {} {plugin} && chown -R {}: {plugins}",
            quoted(&source),
            self.host.username()
        );
        self.host.run_privileged(&command).inspect_err(|e| {
            log::error!("Failed to install plugin with sudo: {e}");
        })?;
        log::info!("Plugin installed successfully with sudo");
        Ok(())
    }

    fn install_without_sudo(&self, extract_path: &Path) -> Result<(), String> {
        log::info!("Installing plugin without sudo...");
        let source = extract_path.join("Hydra");
        std::fs::create_dir_all(&self.plugins).map_err(|e| e.to_string())?;
        let plugin = self.plugin_path();
        if plugin.exists() {
            std::fs::remove_dir_all(&plugin).map_err(|e| e.to_string())?;
        }
        copy_dir(&source, &plugin).map_err(|e| e.to_string())?;
        log::info!("Plugin installed successfully");
        Ok(())
    }

    /// Downloads, extracts and installs the release; the zip and the
    /// extracted folder are removed either way.
    pub fn update_plugin(&self) -> Result<(), String> {
        let temp = self.host.temp_dir();
        let zip = temp.join("Hydra.zip");
        let extract = temp.join("hydra-decky-plugin");
        let mut downloaded = false;
        let mut extracted = false;
        let result = (|| -> Result<(), String> {
            log::info!("Downloading Hydra Decky plugin...");
            let release = self.release_info()?;
            self.host.download(&release.download_url, &zip)?;
            downloaded = true;
            log::info!("Plugin downloaded to: {}", zip.display());
            log::info!("Extracting Hydra Decky plugin...");
            if extract.exists() {
                std::fs::remove_dir_all(&extract).map_err(|e| e.to_string())?;
            }
            std::fs::create_dir_all(&extract).map_err(|e| e.to_string())?;
            extracted = true;
            self.host
                .extract(&zip, &extract)
                .map_err(|_| "Failed to extract plugin".to_string())?;
            log::info!("Plugin extracted to: {}", extract.display());
            if self.needs_sudo() {
                self.install_with_sudo(&extract)?;
            } else {
                self.install_without_sudo(&extract)?;
            }
            log::info!("Plugin update completed successfully");
            Ok(())
        })();
        if let Err(e) = &result {
            log::error!("Failed to update plugin: {e}");
        }
        if downloaded {
            match std::fs::remove_file(&zip) {
                Ok(()) => log::info!("Cleaned up downloaded zip file"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => log::error!("Failed to clean up zip file: {e}"),
            }
        }
        if extracted {
            match std::fs::remove_dir_all(&extract) {
                Ok(()) => log::info!("Cleaned up extraction directory"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => log::error!("Failed to clean up extraction directory: {e}"),
            }
        }
        result
    }

    /// The startup check on Linux: only an installed plugin is updated.
    pub fn check_and_update_if_outdated(&self) {
        if !self.plugin_path().exists() {
            log::info!("Hydra Decky plugin not installed, skipping update check");
            return;
        }
        if !self.package_json().exists() {
            log::info!("Hydra Decky plugin package.json not found, skipping update");
            return;
        }
        let run = || -> Result<(), String> {
            let release = self.release_info()?;
            let current = self.version_to_compare();
            if current.as_deref() != Some(release.version.as_str()) {
                log::info!(
                    "Hydra Decky plugin is outdated. Current: {}, Expected: {}. Updating...",
                    current.as_deref().unwrap_or("undefined"),
                    release.version
                );
                self.update_plugin()?;
                log::info!("Hydra Decky plugin updated successfully");
            } else {
                log::info!(
                    "Hydra Decky plugin is up to date ({})",
                    current.unwrap_or_default()
                );
            }
            Ok(())
        };
        if let Err(e) = run() {
            log::error!("Error checking/updating Hydra Decky plugin: {e}");
        }
    }

    /// After an update: the installed version, else the release's.
    fn after_update(&self, release: &Release) -> VersionCheck {
        let current = if self.package_json().exists() {
            self.installed_version().ok().flatten()
        } else {
            Some(release.version.clone())
        };
        VersionCheck {
            exists: true,
            outdated: false,
            current_version: current,
            expected_version: release.version.clone(),
        }
    }

    /// Installs a missing plugin, updates an outdated one.
    pub fn check_plugin_version(&self) -> VersionCheck {
        let release = match self.release_info() {
            Ok(release) => release,
            Err(e) => {
                log::error!("Error fetching release info: {e}");
                return VersionCheck {
                    exists: false,
                    outdated: true,
                    current_version: None,
                    expected_version: "unknown".into(),
                };
            }
        };
        let failed = || VersionCheck {
            exists: false,
            outdated: true,
            current_version: None,
            expected_version: release.version.clone(),
        };
        if !self.plugin_path().exists() {
            log::info!("Hydra Decky plugin folder not found, installing...");
            return match self.update_plugin() {
                Ok(()) => self.after_update(&release),
                Err(e) => {
                    log::error!("Failed to install plugin: {e}");
                    failed()
                }
            };
        }
        if !self.package_json().exists() {
            log::info!("Hydra Decky plugin package.json not found, installing...");
            return match self.update_plugin() {
                Ok(()) => self.after_update(&release),
                Err(e) => {
                    log::error!("Error checking Hydra Decky plugin version: {e}");
                    failed()
                }
            };
        }
        let current = self.version_to_compare();
        if current.as_deref() != Some(release.version.as_str()) {
            log::info!(
                "Hydra Decky plugin is outdated. Current: {}, Expected: {}",
                current.as_deref().unwrap_or("undefined"),
                release.version
            );
            return match self.update_plugin() {
                Ok(()) => self.after_update(&release),
                Err(e) => {
                    log::error!("Error checking Hydra Decky plugin version: {e}");
                    failed()
                }
            };
        }
        log::info!(
            "Hydra Decky plugin is up to date ({})",
            current.as_deref().unwrap_or_default()
        );
        VersionCheck {
            exists: true,
            outdated: false,
            current_version: current,
            expected_version: release.version,
        }
    }

    /// Installs the plugin, or updates an outdated one.
    pub fn install(&self) -> InstallResult {
        log::info!("Installing/updating Hydra Decky plugin...");
        let result = self.check_plugin_version();
        let path = self.plugin_path();
        if result.exists && !result.outdated {
            log::info!("Plugin installed successfully");
            InstallResult {
                success: true,
                path,
                current_version: result.current_version,
                expected_version: result.expected_version,
                error: None,
            }
        } else {
            log::error!("Failed to install plugin");
            InstallResult {
                success: false,
                path,
                current_version: result.current_version,
                expected_version: result.expected_version,
                error: Some("Plugin installation failed".into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSION: &str = "1.3.0";

    /// Its "zip" is extracted as the release's `Hydra` folder.
    struct FakeHost {
        temp: PathBuf,
    }

    impl Host for FakeHost {
        fn release(&self) -> Result<Release, String> {
            Ok(Release {
                version: VERSION.into(),
                download_url: "Hydra.zip".into(),
            })
        }

        fn download(&self, _: &str, to: &Path) -> Result<(), String> {
            std::fs::write(to, "zip").map_err(|e| e.to_string())
        }

        fn extract(&self, _: &Path, output: &Path) -> Result<(), String> {
            write_package(&output.join("Hydra"), &package(VERSION));
            Ok(())
        }

        fn run_privileged(&self, command: &str) -> Result<(), String> {
            Err(format!("not expected: {command}"))
        }

        fn temp_dir(&self) -> PathBuf {
            self.temp.clone()
        }

        fn username(&self) -> String {
            "deck".into()
        }
    }

    fn package(version: &str) -> String {
        format!("{{\"version\":\"{version}\"}}")
    }

    fn write_package(plugin: &Path, text: &str) {
        std::fs::create_dir_all(plugin).unwrap();
        std::fs::write(plugin.join("package.json"), text).unwrap();
    }

    /// Runs `test` on a home folder whose plugin has this `package.json`.
    fn with_installed(name: &str, text: &str, test: impl Fn(&DeckyPlugin<FakeHost>)) {
        let home = std::env::temp_dir().join(format!("hydra-decky-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let temp = home.join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        let plugin = DeckyPlugin::new(FakeHost { temp }, &home);
        write_package(&plugin.plugin_path(), text);
        test(&plugin);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_broken_package_json_is_installed_again() {
        let whole = package("1.2.0");
        for (case, text) in ["", &whole[..whole.len() / 2], "\0\0\0"].iter().enumerate() {
            with_installed(&format!("start-{case}"), text, |plugin| {
                assert!(plugin.installed_version().is_err());
                plugin.check_and_update_if_outdated();
                assert_eq!(plugin.installed_version(), Ok(Some(VERSION.into())));
            });
            with_installed(&format!("button-{case}"), text, |plugin| {
                let installed = plugin.install();
                assert!(installed.success);
                assert_eq!(installed.current_version.as_deref(), Some(VERSION));
            });
        }
    }
}

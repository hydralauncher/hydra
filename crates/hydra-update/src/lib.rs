//! Hydra's auto-updater.
//!
//! - **Release feed** (first choice): hydra-api's `GET /neo/releases`, the
//!   signed manifests of the newest stable release and prerelease, with the
//!   rollout decided here ([`releases`]). `HYDRA_UPDATE_RELEASES_FEED`
//!   overrides its URL; `off` turns it off.
//! - **Rollback** ([`health`]): the old files stay until the new build ran a
//!   minute or quit cleanly; one that keeps dying is undone.
//! - **Feed** (fallback, when the release feed fails): a folder (any static
//!   HTTP host, or a GitHub release through
//!   `https://github.com/<owner>/<repo>/releases/latest/download`) holding
//!   electron-builder's update info files: `latest.yml` (Windows),
//!   `latest-linux.yml` / `latest-linux-arm64.yml`, `latest-mac.yml`, next to
//!   the release files they name. `HYDRA_UPDATE_FEED_URL` at build time (or
//!   in `.env`), overridden at run time by the same variable; empty = off.
//! - **Check**: the platform's file, its version against ours (semver, no
//!   downgrades), the release file for this platform.
//! - **Verify**: the download's sha512 against the info file, plus, when the
//!   build has `HYDRA_UPDATE_PUBLIC_KEY`, the info file's Ed25519 signature
//!   (`<file>.sig`).
//! - **Download** into `updater/pending` in Hydra's data folder
//!   (`update-info.json`: a finished download is reused), then **stage**:
//!   the Windows zip is unpacked into `updater/staged/<version>`; a Linux
//!   AppImage is staged as it is; the macOS zip is unpacked and its app's
//!   code signature checked ([`bundle`]).
//! - **Install** when the app quits or restarts: Windows swaps the app
//!   folder's files (the running files are renamed out of the way, then
//!   removed by the next start), Linux replaces the AppImage, macOS swaps
//!   the whole app bundle. A restart
//!   starts the new build with `--updated-from <pid>`, which waits for this
//!   process to exit before it takes the single-instance lock.

pub mod apply;
#[cfg(target_os = "macos")]
pub mod bundle;
pub mod download;
pub mod health;
pub mod manifest;
pub mod pr_builds;
pub mod releases;
pub mod stage;
pub mod verify;

use std::path::{Path, PathBuf};

/// The feed and its key: the build's values, each overridable at run time.
#[derive(Clone, Debug, Default)]
pub struct Config {
    pub feed_url: Option<String>,
    pub public_key: Option<Vec<u8>>,
    pub releases_url: Option<String>,
    /// hydra-api's `/neo/releases`.
    pub releases_feed: Option<String>,
}

fn configured(name: &str, built: &str) -> Option<String> {
    let value = std::env::var(name).unwrap_or_else(|_| built.to_string());
    let value = value.trim().to_string();
    (!value.is_empty()).then_some(value)
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let feed_url = configured(
            "HYDRA_UPDATE_FEED_URL",
            env!("HYDRA_BUILD_HYDRA_UPDATE_FEED_URL"),
        );
        let key = configured(
            "HYDRA_UPDATE_PUBLIC_KEY",
            env!("HYDRA_BUILD_HYDRA_UPDATE_PUBLIC_KEY"),
        );
        let releases_url = configured(
            "HYDRA_UPDATE_RELEASES_URL",
            env!("HYDRA_BUILD_HYDRA_UPDATE_RELEASES_URL"),
        );
        let releases_feed = match std::env::var("HYDRA_UPDATE_RELEASES_FEED") {
            Ok(url) if url.trim() == "off" => None,
            Ok(url) if !url.trim().is_empty() => Some(url.trim().to_string()),
            _ => {
                let api = hydra_core::config::release_api_url();
                let api = api.trim().trim_end_matches('/');
                (!api.is_empty()).then(|| format!("{api}/neo/releases"))
            }
        };
        Ok(Config {
            releases_feed,
            feed_url,
            public_key: verify::public_key(key.as_deref().unwrap_or_default())?,
            releases_url,
        })
    }

    /// The page the manual-only card opens: the configured one, else the
    /// GitHub release page behind a `releases/latest/download` feed.
    pub fn releases_page(&self) -> Option<String> {
        if let Some(url) = &self.releases_url {
            return Some(url.clone());
        }
        let feed = self.feed_url.as_deref()?.trim_end_matches('/');
        feed.strip_suffix("/download")
            .filter(|page| page.contains("github.com/") && page.ends_with("/releases/latest"))
            .map(str::to_string)
    }
}

/// This platform's update info file: `latest` plus the platform suffix
/// electron-builder publishes.
pub fn channel_file() -> &'static str {
    if cfg!(windows) {
        "latest.yml"
    } else if cfg!(target_os = "macos") {
        "latest-mac.yml"
    } else if cfg!(target_arch = "aarch64") {
        "latest-linux-arm64.yml"
    } else {
        "latest-linux.yml"
    }
}

/// How this copy of the app can be updated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Windows: the app folder (`hydra.exe` and its DLLs) is replaced from
    /// the release zip.
    Folder { dir: PathBuf, exe_name: String },
    /// Linux: the AppImage file the app runs from (`$APPIMAGE`).
    AppImage { path: PathBuf },
    /// macOS: the app bundle (`Hydra.app`), replaced as a whole from the
    /// release zip.
    Bundle { path: PathBuf, exe_name: String },
    /// Only a link to the release page: a read-only Windows or macOS
    /// install (a disk image, another user's app), Linux outside an AppImage
    /// (.deb, Flatpak), and Hydra's dev builds.
    /// Everything else installs every update: they aren't optional.
    Manual { reason: String },
}

impl Target {
    pub fn can_install(&self) -> bool {
        !matches!(self, Target::Manual { .. })
    }

    /// The release files this target installs, in order of preference.
    pub fn extensions(&self) -> &'static [&'static str] {
        match self {
            // a folder update, else an NSIS-style installer
            Target::Folder { .. } => &["zip", "exe"],
            Target::AppImage { .. } => &["AppImage"],
            Target::Bundle { .. } => &["zip"],
            Target::Manual { .. } => {
                if cfg!(windows) {
                    &["zip", "exe"]
                } else if cfg!(target_os = "macos") {
                    &["dmg", "zip"]
                } else {
                    &["AppImage", "deb", "rpm"]
                }
            }
        }
    }
}

/// A cargo output folder (`target/debug`): never installed over.
pub fn is_cargo_output(dir: &Path) -> bool {
    dir.join(".fingerprint").is_dir() && dir.join("deps").is_dir()
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".hydra-update-probe-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Where this copy installs updates. `HYDRA_UPDATE_INSTALL_DIR` (Windows,
/// macOS) and `APPIMAGE` (Linux) point the install at a fixture in tests.
#[cfg(target_os = "macos")]
pub fn detect_target() -> Target {
    match std::env::current_exe() {
        Ok(exe) => bundle::target(&exe),
        Err(_) => Target::Manual {
            reason: "no executable path".into(),
        },
    }
}

#[cfg(not(target_os = "macos"))]
pub fn detect_target() -> Target {
    let manual = |reason: &str| Target::Manual {
        reason: reason.into(),
    };
    if cfg!(windows) {
        let exe = std::env::current_exe().ok();
        let exe_name = exe
            .as_ref()
            .and_then(|e| e.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "hydra.exe".into());
        let (dir, overridden) = match std::env::var_os("HYDRA_UPDATE_INSTALL_DIR") {
            Some(dir) => (PathBuf::from(dir), true),
            None => match exe.as_ref().and_then(|e| e.parent()) {
                Some(dir) => (dir.to_path_buf(), false),
                None => return manual("no executable path"),
            },
        };
        if !overridden && is_cargo_output(&dir) {
            return manual("development build");
        }
        if !writable(&dir) {
            return manual("the install folder is read-only");
        }
        return Target::Folder { dir, exe_name };
    }
    match std::env::var_os("APPIMAGE") {
        Some(path) if !path.is_empty() => Target::AppImage {
            path: PathBuf::from(path),
        },
        _ => manual("not running from an AppImage"),
    }
}

pub fn running_program() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
}

/// An update the feed offers.
#[derive(Clone, Debug)]
pub struct Release {
    pub info: manifest::UpdateInfo,
    pub file: manifest::FileInfo,
    /// The file's resolved URL.
    pub url: String,
    pub file_name: String,
}

impl Release {
    pub fn version(&self) -> &str {
        &self.info.version
    }
}

/// The HTTP client for the feed and the downloads: no total timeout (a
/// download can take minutes), 30 s per read and connect.
pub fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("HydraNeo-Updater/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(30))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::blocking::Client::new())
}

/// The feed's newer release for this target, if any.
pub fn check(
    client: &reqwest::blocking::Client,
    config: &Config,
    target: &Target,
    current_version: &str,
) -> Result<Option<Release>, String> {
    let feed = config
        .feed_url
        .as_deref()
        .ok_or_else(|| "no update feed configured".to_string())?;
    let info_url = manifest::resolve(feed, channel_file());
    let bytes = download::fetch(client, &info_url)?;
    if let Some(key) = &config.public_key {
        let signature = download::fetch(client, &format!("{info_url}.sig"))?;
        verify::check_signature(&bytes, &String::from_utf8_lossy(&signature), key)?;
    }
    let text = String::from_utf8(bytes).map_err(|_| "update info is not UTF-8".to_string())?;
    let info = manifest::parse(&text)?;
    if !manifest::is_newer(&info.version, current_version) {
        log::info!(
            "Update for version {current_version} is not available (latest version: {})",
            info.version
        );
        return Ok(None);
    }
    let files = info.file_list();
    let file = manifest::pick(&files, target.extensions(), cfg!(target_arch = "aarch64"))
        .cloned()
        .ok_or_else(|| format!("no release file for this platform in {}", info.version))?;
    let ext = file
        .url
        .rsplit('.')
        .next()
        .filter(|e| e.len() <= 8)
        .unwrap_or("bin");
    let file_name = manifest::safe_file_name(&file.url, ext);
    Ok(Some(Release {
        url: manifest::resolve(feed, &file.url),
        file,
        file_name,
        info,
    }))
}

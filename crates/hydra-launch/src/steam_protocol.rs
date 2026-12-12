//! Steam protocol launches: a Steam game whose executable lives in its
//! Steam install launches through Steam (`steam://rungameid/<id>`, or
//! `steam://run/<id>//<args>/` with the launch options), so Steam's
//! overlay, DRM and Proton apply; when Steam can't be opened, the
//! executable launches directly.

use std::path::{Path, PathBuf};

use hydra_core::steam_apps;

/// A launch through Steam: the URL, the install and its Proton prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamProtocolLaunch {
    pub url: String,
    pub install_directory: PathBuf,
    pub compatibility_prefix_path: PathBuf,
}

/// Percent-encodes like `encodeURIComponent`.
fn encode_uri_component(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The arguments after `%command%` (or the whole options without it) go to
/// Steam's run URL.
pub fn launch_url(app_id: &str, launch_options: Option<&str>) -> String {
    let options = launch_options.map(str::trim).unwrap_or_default();
    let args = match options.find("%command%") {
        Some(index) => options[index + "%command%".len()..].trim(),
        None => options,
    };
    if args.is_empty() {
        format!("steam://rungameid/{app_id}")
    } else {
        format!("steam://run/{app_id}//{}/", encode_uri_component(args))
    }
}

/// `<library>/steamapps/compatdata/<id>/pfx` from
/// `<library>/steamapps/common/<game>`.
pub fn compatibility_prefix_path(install_directory: &Path, app_id: &str) -> PathBuf {
    install_directory
        .parent()
        .and_then(Path::parent)
        .unwrap_or(install_directory)
        .join("compatdata")
        .join(app_id)
        .join("pfx")
}

/// The launch through Steam, or None when the executable isn't in the
/// app's Steam install.
pub fn resolve(
    app_id: &str,
    executable: &str,
    launch_options: Option<&str>,
    libraries: &[PathBuf],
) -> Option<SteamProtocolLaunch> {
    let install_directory =
        steam_apps::install_directory_for_executable(app_id, Path::new(executable), libraries)?;
    Some(SteamProtocolLaunch {
        url: launch_url(app_id, launch_options),
        compatibility_prefix_path: compatibility_prefix_path(&install_directory, app_id),
        install_directory,
    })
}

/// How a launch through Steam went.
#[derive(Debug, PartialEq, Eq)]
pub enum Dispatch<T> {
    /// Steam took the URL.
    Steam,
    /// Opening the URL failed; the direct launch's result.
    Fallback(T),
}

/// Opens the URL, else the fallback with the
/// compatibility prefix.
pub fn dispatch<T>(
    target: &SteamProtocolLaunch,
    open_external: impl FnOnce(&str) -> bool,
    fallback: impl FnOnce(&Path) -> T,
) -> Dispatch<T> {
    if open_external(&target.url) {
        Dispatch::Steam
    } else {
        Dispatch::Fallback(fallback(&target.compatibility_prefix_path))
    }
}

/// Opens a `steam://` URL with the desktop's default handler.
pub fn open_external(url: &str) -> bool {
    crate::open_path(url)
}

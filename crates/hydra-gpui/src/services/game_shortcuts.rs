//! Desktop and Start Menu shortcuts that open
//! `hydralauncher://run?shop=…&objectId=…` with this executable, with the
//! game's icon converted to `.ico` under `<userData>/Assets`. Windows gets an
//! `.url` internet shortcut with the link alone (a `.lnk` when the protocol
//! isn't registered to this executable); Linux gets a `.desktop` launcher.
//!
//! Also the shortcuts made when a download's executable is found: the
//! desktop and (Windows) Start Menu shortcuts, unless "create shortcuts" is
//! off.
//!
//! `HYDRA_SHORTCUTS_PATH=<folder>` puts every shortcut under
//! `<folder>/Desktop` and `<folder>/Start Menu/Programs` instead of the real
//! ones. Test runs (`HYDRA_LIBRARY_SYNC_DRY_RUN`) without it skip the
//! shortcuts of a found executable.

use std::path::{Path, PathBuf};

use base64::Engine;
use hydra_db::keys;
use serde_json::{Map, Value};

use gpui::App;

use crate::app;
use crate::components::toast;

/// "desktop" | "start_menu"
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Location {
    Desktop,
    StartMenu,
}

impl Location {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "desktop" => Some(Self::Desktop),
            "start_menu" => Some(Self::StartMenu),
            _ => None,
        }
    }
}

/// The name with ASCII letters, digits and spaces only.
pub fn remove_symbols(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
        .collect()
}

/// `hydralauncher://run?shop=…&objectId=…`.
pub fn run_deep_link(shop: &str, object_id: &str) -> String {
    hydra_core::steam_shortcuts::run_deep_link(shop, object_id)
}

fn output_dir(location: Location) -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("HYDRA_SHORTCUTS_PATH").filter(|v| !v.is_empty()) {
        let root = PathBuf::from(root);
        return Some(match location {
            Location::Desktop => root.join("Desktop"),
            Location::StartMenu => root.join("Start Menu").join("Programs"),
        });
    }
    if cfg!(windows) && location == Location::StartMenu {
        return std::env::var_os("APPDATA").map(|a| {
            PathBuf::from(a)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
        });
    }
    dirs::desktop_dir()
}

/// One shortcut for a library game, on a worker thread.
pub fn create(
    handles: &Handles,
    shop: &str,
    object_id: &str,
    location: Location,
) -> Result<PathBuf, String> {
    let db = handles.0.clone().ok_or("no database")?;
    let key = keys::game(shop, object_id);
    let game: Map<String, Value> = db
        .get_in(keys::GAMES, &key)
        .ok_or("Could not find this game in your library.")?;
    let text = |k: &str| {
        game.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    if shop == "launchbox" {
        let disc = text("selectedDiscPath").or_else(|| {
            game.get("discs")
                .and_then(Value::as_array)
                .and_then(|d| d.first())
                .and_then(|d| d.get("path"))
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        if !disc.is_some_and(|d| Path::new(&d).exists()) {
            return Err("Classic games need an available disc before creating a shortcut.".into());
        }
    }
    if location == Location::StartMenu && !cfg!(windows) {
        return Err("Start Menu shortcuts are only available on Windows.".into());
    }
    let title = text("title").unwrap_or_default();
    let name = {
        let cleaned = remove_symbols(&title).trim().to_string();
        if cleaned.is_empty() {
            object_id.to_string()
        } else {
            cleaned
        }
    };
    let deep_link = run_deep_link(shop, object_id);
    let output = output_dir(location).ok_or("Could not resolve the shortcut output folder.")?;
    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;

    let assets = if shop == "custom" {
        None
    } else {
        game_assets(handles, shop, object_id)
    };
    let asset = |k: &str| {
        assets
            .as_ref()
            .and_then(|a| a.get(k))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let icon = download_icon(
        shop,
        object_id,
        &[
            text("customIconUrl"),
            asset("iconUrl"),
            text("iconUrl"),
            asset("coverImageUrl"),
        ],
    );
    // the AppImage or snap command, not the running
    // binary (an AppImage's is in a mount that goes away when Hydra exits)
    let executable = std::path::PathBuf::from(hydra_core::steam_shortcuts::hydra_executable_path());
    if executable.as_os_str().is_empty() {
        return Err("Failed to find the Hydra executable.".into());
    }
    write_shortcut(&output, &name, &deep_link, icon.as_deref(), &executable).map_err(|()| {
        if cfg!(windows) {
            let place = if location == Location::Desktop {
                "desktop"
            } else {
                "Start Menu"
            };
            format!("Failed to create {place} shortcut in {}.", output.display())
        } else {
            "Failed to create desktop shortcut.".into()
        }
    })
}

/// One shortcut in `output` that opens the deep link: an `.url` internet
/// shortcut on Windows (a `.lnk` running `executable <deep link>` when the
/// protocol isn't registered to this executable), a `.desktop` launcher
/// running it on Linux.
fn write_shortcut(
    output: &Path,
    name: &str,
    deep_link: &str,
    icon: Option<&Path>,
    executable: &Path,
) -> Result<PathBuf, ()> {
    if cfg!(windows) {
        let link = output.join(format!("{name}.lnk"));
        let url = output.join(format!("{name}.url"));
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_file(&url);
        let icon_location = icon.unwrap_or(executable).to_string_lossy().to_string();
        if !crate::services::deeplink::registered_to_this_exe()
            && windows_lnk(&link, executable, deep_link, &icon_location).is_ok()
            && link.exists()
        {
            return Ok(link);
        }
        std::fs::write(&url, internet_shortcut(deep_link, &icon_location)).map_err(|_| ())?;
        return Ok(url);
    }

    if cfg!(target_os = "linux") {
        let file = output.join(format!("{name}.desktop"));
        let quote = |v: &str| format!("\"{}\"", v.replace('"', "\\\""));
        let mut content = format!(
            "#!/usr/bin/env xdg-open\n[Desktop Entry]\nVersion=1.0\nType=Application\nTerminal=false\nExec={} {}\nName={name}\n",
            quote(&executable.to_string_lossy()),
            quote(deep_link)
        );
        if let Some(icon) = icon {
            content.push_str(&format!("Icon={}\n", icon.display()));
        }
        std::fs::write(&file, content).map_err(|_| ())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755));
        }
        return Ok(file);
    }

    // TODO(shortcuts): macOS.
    Err(())
}

fn internet_shortcut(deep_link: &str, icon: &str) -> Vec<u8> {
    let content =
        format!("[InternetShortcut]\r\nURL={deep_link}\r\nIconFile={icon}\r\nIconIndex=0\r\n");
    if content.is_ascii() {
        return content.into_bytes();
    }
    std::iter::once(0xFEFF)
        .chain(content.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// The shortcuts of a game whose executable was just found: the desktop,
/// and the Start Menu on Windows; the icon is
/// `<assets>/<shop>-<objectId>/icon.ico` (made from the shop icon, the
/// record's icon or the cover). The written files.
#[allow(clippy::too_many_arguments)]
pub fn create_bound_shortcuts(
    db: &hydra_db::Db,
    api: Option<&hydra_core::api::HydraApi>,
    shop: &str,
    object_id: &str,
    title: &str,
    desktop: &Path,
    start_menu: Option<&Path>,
    assets_root: &Path,
    executable: &Path,
) -> Vec<PathBuf> {
    let name = {
        let cleaned = remove_symbols(title).trim().to_string();
        if cleaned.is_empty() {
            object_id.to_string()
        } else {
            cleaned
        }
    };
    let deep_link = run_deep_link(shop, object_id);
    let icon = bound_icon(db, api, shop, object_id, assets_root);
    let mut written = Vec::new();
    for output in std::iter::once(desktop).chain(start_menu) {
        if std::fs::create_dir_all(output).is_err() {
            continue;
        }
        match write_shortcut(output, &name, &deep_link, icon.as_deref(), executable) {
            Ok(file) => {
                log::info!(
                    "[GameFilesManager] Created a shortcut for {object_id}: {}",
                    file.display()
                );
                written.push(file);
            }
            Err(()) => log::error!("[GameFilesManager] Error creating a shortcut: {object_id}"),
        }
    }
    written
}

/// `icon.ico` in the game's assets folder, kept once made.
fn bound_icon(
    db: &hydra_db::Db,
    api: Option<&hydra_core::api::HydraApi>,
    shop: &str,
    object_id: &str,
    assets_root: &Path,
) -> Option<PathBuf> {
    if shop == "custom" {
        return None;
    }
    let path = assets_root
        .join(format!("{shop}-{object_id}"))
        .join("icon.ico");
    if path.exists() {
        return Some(path);
    }
    let game: Option<Map<String, Value>> = db.get_in(keys::GAMES, &keys::game(shop, object_id));
    let assets = api
        .and_then(|api| {
            crate::services::game_assets::get_game_assets(db, api, shop, object_id, false)
        })
        .or_else(|| db.get_in(keys::GAME_SHOP_ASSETS, &keys::game(shop, object_id)));
    let text = |m: &Option<Map<String, Value>>, k: &str| {
        m.as_ref()
            .and_then(|m| m.get(k))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let sources = [
        text(&assets, "iconUrl"),
        text(&game, "iconUrl"),
        text(&assets, "coverImageUrl"),
    ];
    write_icon(&path, &sources)
}

/// The shortcuts of a newly bound executable, on the binding thread (the
/// preference, the test guard and the real folders).
pub fn on_executable_bound(key: &str, game: &Map<String, Value>) {
    let Some((shop, object_id)) = key.split_once(':') else {
        return;
    };
    let fixture = std::env::var_os("HYDRA_SHORTCUTS_PATH").is_some_and(|v| !v.is_empty());
    let test_run =
        std::env::var_os("HYDRA_LIBRARY_SYNC_DRY_RUN").is_some_and(|v| !v.is_empty() && v != "0");
    if !fixture && test_run {
        eprintln!("[shortcuts] dry run: skipped the shortcuts of {key}");
        return;
    }
    let Some(db) = HANDLES.get().map(|h| h.0.clone()) else {
        return;
    };
    let api = HANDLES.get().map(|h| h.1.clone());
    if cfg!(windows) || cfg!(target_os = "linux") {
        let prefs: Option<Map<String, Value>> = db.get(keys::USER_PREFERENCES);
        let enabled = prefs
            .as_ref()
            .and_then(|p| p.get("createStartMenuShortcut"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if !enabled {
            return;
        }
    }
    let (Some(desktop), Some(assets_root), Ok(executable)) = (
        output_dir(Location::Desktop),
        hydra_db::paths::native_user_data().map(|d| d.join("Assets")),
        std::env::current_exe(),
    ) else {
        return;
    };
    let start_menu = cfg!(windows)
        .then(|| output_dir(Location::StartMenu))
        .flatten();
    let title = game
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    create_bound_shortcuts(
        &db,
        api.as_deref(),
        shop,
        object_id,
        &title,
        &desktop,
        start_menu.as_deref(),
        &assets_root,
        &executable,
    );
}

/// The database and API for `on_executable_bound` (taken on the UI thread).
static HANDLES: std::sync::OnceLock<(
    std::sync::Arc<hydra_db::Db>,
    std::sync::Arc<hydra_core::api::HydraApi>,
)> = std::sync::OnceLock::new();

/// Takes the handles `on_executable_bound` needs (UI thread, at startup).
pub fn init() {
    let _ = HANDLES.set((app::db(), app::api()));
}

/// A `.lnk` through WScript.Shell, values passed in the environment so no
/// quoting can break the script.
#[cfg(windows)]
fn windows_lnk(link: &Path, target: &Path, arguments: &str, icon: &str) -> Result<(), String> {
    if hydra_core::test_mode::block("shortcut creation (powershell)") {
        return Err("Big Picture test run".into());
    }
    use std::os::windows::process::CommandExt;
    let script = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:HYDRA_LNK); \
        $s.TargetPath = $env:HYDRA_LNK_TARGET; $s.Arguments = $env:HYDRA_LNK_ARGS; \
        $s.IconLocation = $env:HYDRA_LNK_ICON; \
        $s.WorkingDirectory = [System.IO.Path]::GetDirectoryName($env:HYDRA_LNK_TARGET); $s.Save()";
    let status = hydra_core::process::command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("HYDRA_LNK", link)
        .env("HYDRA_LNK_TARGET", target)
        .env("HYDRA_LNK_ARGS", arguments)
        .env("HYDRA_LNK_ICON", icon)
        .creation_flags(0x0800_0000)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("powershell exited with {status}"))
    }
}

#[cfg(not(windows))]
fn windows_lnk(_: &Path, _: &Path, _: &str, _: &str) -> Result<(), String> {
    Err("not windows".into())
}

/// The game's shop assets (an Epic game's defaults resolved), else the
/// stored shop assets when the API fails.
fn game_assets(handles: &Handles, shop: &str, object_id: &str) -> Option<Value> {
    let db = handles.0.clone()?;
    if let Some(api) = handles.1.clone()
        && let Some(assets) =
            crate::services::game_assets::get_game_assets(&db, &api, shop, object_id, false)
    {
        return Some(Value::Object(assets));
    }
    db.get_in::<Value>(keys::GAME_SHOP_ASSETS, &keys::game(shop, object_id))
}

/// The first source that decodes, as a 256x256 `.ico` cached by a hash of
/// its URL.
fn download_icon(shop: &str, object_id: &str, sources: &[Option<String>]) -> Option<PathBuf> {
    let valid: Vec<&String> = sources
        .iter()
        .flatten()
        .filter(|u| {
            u.starts_with("http://") || u.starts_with("https://") || u.starts_with("local:")
        })
        .collect();
    let first = valid.first()?;
    let hash: String = base64::engine::general_purpose::STANDARD
        .encode(first.as_bytes())
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect();
    let dir = hydra_db::paths::native_user_data()?
        .join("Assets")
        .join(format!("{shop}-{object_id}"));
    let path = dir.join(format!("icon-{hash}.ico"));
    if path.exists() {
        return Some(path);
    }
    write_icon(&path, sources)
}

/// The first of `sources` (http(s) or `local:`) that converts, written to
/// `path` as a 256x256 `.ico` (an `.ico` source is copied as is).
fn write_icon(path: &Path, sources: &[Option<String>]) -> Option<PathBuf> {
    let valid: Vec<&String> = sources
        .iter()
        .flatten()
        .filter(|u| {
            u.starts_with("http://") || u.starts_with("https://") || u.starts_with("local:")
        })
        .collect();
    if valid.is_empty() {
        return None;
    }
    std::fs::create_dir_all(path.parent()?).ok()?;
    let path = path.to_path_buf();
    for url in valid {
        let bytes = if let Some(local) = url.strip_prefix("local:") {
            std::fs::read(local).ok()
        } else {
            hydra_store::http_client()
                .get(url.as_str())
                .send()
                .and_then(|r| r.error_for_status())
                .and_then(|r| r.bytes())
                .ok()
                .map(|b| b.to_vec())
        };
        let Some(bytes) = bytes else { continue };
        if url.to_lowercase().ends_with(".ico") {
            if std::fs::write(&path, &bytes).is_ok() {
                return Some(path);
            }
            continue;
        }
        let Ok(img) = image::load_from_memory(&bytes) else {
            continue;
        };
        // cropped to cover 256x256
        let square = img.resize_to_fill(256, 256, image::imageops::FilterType::Lanczos3);
        if square
            .save_with_format(&path, image::ImageFormat::Ico)
            .is_ok()
        {
            return Some(path);
        }
    }
    log::error!("Failed to download/convert game icon from any source");
    None
}

/// The database and API, taken on the UI thread for the worker.
pub type Handles = (
    Option<std::sync::Arc<hydra_db::Db>>,
    Option<std::sync::Arc<hydra_core::api::HydraApi>>,
);

fn handles() -> Handles {
    (Some(app::db()), Some(app::api()))
}

/// Create on a worker, then the toast.
pub fn create_with_toast(shop: &str, object_id: &str, location: Location, _cx: &mut App) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let handles = handles();
    crate::ui_thread::spawn(
        "create-shortcut",
        move || create(&handles, &shop, &object_id, location).map(|_| ()),
        |result, cx| match result {
            Ok(()) => toast::success(app::tr("game_details.create_shortcut_success"), cx),
            Err(error) => {
                log::error!("Failed to create shortcut: {error}");
                toast::error(app::tr("game_details.create_shortcut_error"), cx);
            }
        },
    );
}

/// The context menu's Create shortcut: the desktop and, on Windows, the
/// Start Menu. `on_done` runs once the toast shows, either way (it clears
/// the menu's in-progress flag).
pub fn create_all_with_toast(
    shop: &str,
    object_id: &str,
    on_done: impl FnOnce(&mut App) + Send + 'static,
    _cx: &mut App,
) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let handles = handles();
    crate::ui_thread::spawn(
        "create-shortcuts",
        move || {
            let mut locations = vec![Location::Desktop];
            if cfg!(windows) {
                locations.push(Location::StartMenu);
            }
            locations
                .into_iter()
                .try_for_each(|location| create(&handles, &shop, &object_id, location).map(|_| ()))
        },
        move |result, cx| {
            match result {
                Ok(()) => toast::success(app::tr("game_details.create_shortcut_success"), cx),
                Err(error) => {
                    log::error!("Failed to create shortcut: {error}");
                    toast::error_with(
                        app::tr("game_details.create_shortcut_error"),
                        error,
                        toast::DEFAULT_MS,
                        cx,
                    );
                }
            }
            on_done(cx);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::internet_shortcut;

    #[test]
    fn internet_shortcut_keeps_non_ascii_icon_paths() {
        let link = "hydralauncher://run?shop=steam&objectId=1";
        let expected = |icon: &str| {
            format!("[InternetShortcut]\r\nURL={link}\r\nIconFile={icon}\r\nIconIndex=0\r\n")
        };

        let ascii = internet_shortcut(link, "C:\\icon.ico");
        assert_eq!(ascii, expected("C:\\icon.ico").into_bytes());

        let wide = internet_shortcut(link, "C:\\Jo\u{e3}o\\icon.ico");
        let units: Vec<u16> = wide
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(wide.len(), units.len() * 2);
        assert_eq!(units[0], 0xFEFF);
        assert_eq!(
            String::from_utf16(&units[1..]).unwrap(),
            expected("C:\\Jo\u{e3}o\\icon.ico")
        );
    }
}

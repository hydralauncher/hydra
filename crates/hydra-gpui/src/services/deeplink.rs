//! `hydralauncher://` links, the protocol registration and the arguments a
//! second instance hands over.

use gpui::App;
use serde_json::Value;

pub const PROTOCOL: &str = "hydralauncher";

/// Hosts that work without bringing the window up (a running app).
const RUNNING_BACKGROUND_HOSTS: [&str; 2] = ["run", "screenshot"];
/// Hosts that start the app without a window (a cold start).
pub const COLD_START_BACKGROUND_HOSTS: [&str; 1] = ["run"];

fn host(uri: &str) -> Option<String> {
    reqwest::Url::parse(uri)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
}

pub fn find(args: &[String]) -> Option<String> {
    args.iter()
        .find(|a| a.starts_with(&format!("{PROTOCOL}://")))
        .cloned()
}

/// The link's host is one of `hosts` (it runs without the window).
pub fn is_background(uri: Option<&str>, hosts: &[&str]) -> bool {
    uri.and_then(host)
        .is_some_and(|h| hosts.contains(&h.as_str()))
}

/// A second instance started: bring the window up unless the link runs in
/// the background, then handle the link.
pub fn on_second_instance(args: Vec<String>, cx: &mut App) {
    let link = find(&args);
    if !is_background(link.as_deref(), &RUNNING_BACKGROUND_HOSTS) {
        show_main_window(cx);
        // `--big-picture` opens Big Picture too
        if args.iter().any(|arg| arg == "--big-picture") {
            crate::big_picture::open(cx);
        }
    }
    if let Some(link) = link {
        handle(&link, cx);
    }
}

/// Links macOS delivered before the UI thread was up (a link that started
/// the app), handled by [`take_pending`].
static PENDING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// macOS: clicking a `hydralauncher://` link doesn't start a second process
/// with the link in its arguments, as on Windows and Linux: LaunchServices
/// sends it to the running app (starting it first if needed) as an "open
/// URLs" event. Each link is then handled like a second instance's.
pub fn on_open_urls(urls: Vec<String>) {
    let prefix = format!("{PROTOCOL}://");
    for link in urls.into_iter().filter(|u| u.starts_with(&prefix)) {
        if crate::ui_thread::ready() {
            crate::ui_thread::invoke(move |cx| on_second_instance(vec![link], cx));
        } else if let Ok(mut pending) = PENDING.lock() {
            pending.push(link);
        }
    }
}

/// The links [`on_open_urls`] kept while the app was starting.
pub fn take_pending() -> Vec<String> {
    PENDING
        .lock()
        .map(|mut pending| std::mem::take(&mut *pending))
        .unwrap_or_default()
}

/// Restores, shows and focuses the main window (the tray brings it back
/// too).
pub fn show_main_window(cx: &mut App) {
    // Big Picture takes the focus while it is open
    if let Some(window) = crate::big_picture::window() {
        let _ = window.update(cx, |_, window, _| window.activate());
        return;
    }
    let Some(window) = crate::shell::main_window(cx) else {
        return;
    };
    let _ = window.update(cx, |_, window, _| {
        if !show_in_place(window) {
            window.set_visible(true);
        }
        window.activate();
        crate::services::main_window::mark_shown();
    });
    // a shown window lost its overlay while hidden
    crate::services::taskbar_badge::reapply(cx);
}

#[cfg(windows)]
fn show_in_place(window: &gpui::Window) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, IsZoomed, SW_SHOWNA, ShowWindowAsync,
    };
    let Ok(RawWindowHandle::Win32(h)) = HasWindowHandle::window_handle(window).map(|h| h.as_raw())
    else {
        return false;
    };
    let hwnd = h.hwnd.get() as HWND;
    unsafe {
        if IsWindowVisible(hwnd) != 0 {
            return true;
        }
        (crate::services::main_window::was_shown() || IsZoomed(hwnd) != 0)
            && ShowWindowAsync(hwnd, SW_SHOWNA) != 0
    }
}

#[cfg(not(windows))]
fn show_in_place(_window: &gpui::Window) -> bool {
    false
}

#[cfg(windows)]
pub fn bring_to_front(window: &gpui::Window, cx: &App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    let Ok(RawWindowHandle::Win32(h)) = HasWindowHandle::window_handle(window).map(|h| h.as_raw())
    else {
        window.activate();
        return;
    };
    let hwnd = h.hwnd.get() as HWND;
    cx.foreground_executor()
        .spawn(async move {
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                BringWindowToTop(hwnd);
                SetForegroundWindow(hwnd);
            }
        })
        .detach();
    window.activate();
}

#[cfg(not(windows))]
pub fn bring_to_front(window: &gpui::Window, _cx: &App) {
    window.activate();
}

/// Handles a `hydralauncher://` link by its host.
pub fn handle(uri: &str, cx: &mut App) {
    let Ok(url) = reqwest::Url::parse(uri) else {
        log::error!("Error handling deep link {uri}");
        return;
    };
    let param = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    match url.host_str().unwrap_or_default() {
        "screenshot" => crate::screenshots::trigger_deeplink(),
        "run" => {
            if let (Some(shop), Some(object_id)) = (param("shop"), param("objectId")) {
                run_game(&shop, &object_id, cx);
            }
        }
        "install-source" => {
            let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
            crate::shell::navigate(format!("/settings{query}"), cx);
        }
        "profile" => {
            if let Some(user_id) = param("userId") {
                crate::shell::navigate(format!("/profile/{user_id}"), cx);
            }
        }
        // the theme store's install button: Settings with the import theme
        // modal
        "install-theme" => {
            if let (Some(theme), Some(author_id), Some(author_name)) =
                (param("theme"), param("authorId"), param("authorName"))
                && !theme.is_empty()
                && !author_id.is_empty()
                && !author_name.is_empty()
            {
                let encode = crate::nav::encode;
                crate::shell::navigate(
                    format!(
                        "/settings?theme={}&authorId={}&authorName={}",
                        encode(&theme),
                        encode(&author_id),
                        encode(&author_name)
                    ),
                    cx,
                );
            }
        }
        // the Steam OpenID return (hydralauncher://steam-connected)
        "steam-connected" => {
            super::steam_openid::close(cx);
            let result = hydra_core::integrations::parse_steam_openid_return(uri)
                .unwrap_or(hydra_core::integrations::OpenIdReturn::Success);
            if let hydra_core::integrations::OpenIdReturn::Error(code) = &result {
                log::error!(target: "steam-sync", "Steam OpenID failed {code} (deep link)");
            }
            crate::pages::settings::integrations::on_steam_openid_return(result, cx);
        }
        other => log::warn!("deep link: unknown host {other:?}"),
    }
}

/// Plays the game; the window only comes up when hideToTrayOnGameStart is off.
fn run_game(shop: &str, object_id: &str, cx: &mut App) {
    let key = format!("{shop}:{object_id}");
    let game: Option<Value> = crate::app::db().get_in(hydra_db::keys::GAMES, &key);
    if game.is_none() {
        log::error!("Game not found {key}");
        return;
    }
    if !super::prefs::flag(&super::prefs::get(), "hideToTrayOnGameStart") {
        show_main_window(cx);
    }
    super::games::play(shop, object_id, cx);
}

/// An installed build (not `cargo run` from a checkout).
pub(crate) fn installed() -> bool {
    if super::pr_builds::running().is_some() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let text = exe.to_string_lossy().to_lowercase();
    let sep = std::path::MAIN_SEPARATOR;
    !cfg!(debug_assertions) && !text.contains(&format!("{sep}target{sep}"))
}

#[cfg(windows)]
fn open_command(exe: &std::path::Path) -> String {
    format!("\"{}\" \"%1\"", exe.to_string_lossy())
}

#[cfg(windows)]
pub(crate) fn registered_to_this_exe() -> bool {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(format!(
            "Software\\Classes\\{PROTOCOL}\\shell\\open\\command"
        ))
        .and_then(|key| key.get_value::<String, _>(""))
        .is_ok_and(|command| command.eq_ignore_ascii_case(&open_command(&exe)))
}

#[cfg(not(windows))]
pub(crate) fn registered_to_this_exe() -> bool {
    false
}

/// Registers the `hydralauncher://` handler. Only installed builds register:
/// a dev build would take the links away from the installed app.
pub fn register_protocol() {
    if !installed() {
        return;
    }
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let result = (|| -> std::io::Result<()> {
            let (key, _) = hkcu.create_subkey(format!("Software\\Classes\\{PROTOCOL}"))?;
            key.set_value("", &format!("URL:{PROTOCOL}"))?;
            key.set_value("URL Protocol", &"")?;
            let (command, _) = key.create_subkey("shell\\open\\command")?;
            command.set_value("", &open_command(&exe))?;
            Ok(())
        })();
        if let Err(error) = result {
            log::error!("Failed to register {PROTOCOL}://: {error}");
        }
    }
    // Linux: the package installs hydralauncher.desktop with the MimeType;
    // make it the scheme's default handler with xdg-settings.
    #[cfg(target_os = "linux")]
    std::thread::spawn(|| {
        use std::process::{Command, Stdio};
        const DESKTOP_FILE: &str = "hydralauncher.desktop";
        // XDG_DATA_HOME, then XDG_DATA_DIRS (a package installed it)
        let home = std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| dirs::home_dir().map(|h| h.join(".local/share")));
        let system = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let installed = home
            .into_iter()
            .chain(
                system
                    .split(':')
                    .filter(|p| !p.is_empty())
                    .map(std::path::PathBuf::from),
            )
            .any(|dir| dir.join("applications").join(DESKTOP_FILE).exists());
        if !installed {
            return;
        }
        let current = hydra_core::process::command("xdg-settings")
            .args(["get", "default-url-scheme-handler", PROTOCOL])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        if current == DESKTOP_FILE {
            return;
        }
        let status = hydra_core::process::command("xdg-settings")
            .args(["set", "default-url-scheme-handler", PROTOCOL, DESKTOP_FILE])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !status.is_ok_and(|s| s.success()) {
            log::error!("Failed to register {PROTOCOL}:// with xdg-settings");
        }
    });
    // macOS registers through Info.plist CFBundleURLTypes (tools/bundle.sh)
    // and receives the links through `on_open_urls`.
}

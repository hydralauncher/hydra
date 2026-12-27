//! Run at startup: a login item per OS.
//!
//! - Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value
//!   `Hydra` = `"<exe>"` plus ` --hidden` when "start minimized" is on.
//! - Linux: `~/.config/autostart/Hydra.desktop` (`Exec=<exe> --hidden`).
//! - macOS: a login item through System Events (`hidden` property).
//!
//! Dev builds don't touch the OS: a login item pointing at `target\debug`
//! would outlive the checkout. `HYDRA_TEST_AUTO_LAUNCH=1` lifts that for
//! testing.

/// The login items' name, the same one the Electron app used, so both apps
/// write the same entry.
pub const APP_NAME: &str = "Hydra";

#[cfg(windows)]
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

#[cfg(windows)]
const RUN_NAME: &str = "Hydra Neo";

#[cfg(windows)]
const STARTUP_APPROVED_KEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";

/// An installed build, not `cargo run`.
fn packaged() -> bool {
    if std::env::var_os("HYDRA_TEST_AUTO_LAUNCH").is_some() {
        return true;
    }
    if super::pr_builds::running().is_some() || hydra_core::config::mac_test_version().is_some() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let text = exe.to_string_lossy().to_lowercase();
    let sep = std::path::MAIN_SEPARATOR;
    !cfg!(debug_assertions) && !text.contains(&format!("{sep}target{sep}"))
}

/// Whether Hydra can be a login item. A portable copy may be gone at the next
/// login, and one with its own data folder (`HYDRA_USER_DATA`) would start on
/// the user's: a login item holds no environment.
pub fn available() -> bool {
    can_start_at_login(|name| std::env::var_os(name).is_some())
}

fn can_start_at_login(set: impl Fn(&str) -> bool) -> bool {
    set("HYDRA_TEST_AUTO_LAUNCH") || !(set("PORTABLE_EXECUTABLE_FILE") || set("HYDRA_USER_DATA"))
}

/// The program the login item starts (an AppImage starts itself, not the
/// mounted binary inside it).
fn app_path() -> Option<String> {
    if cfg!(target_os = "linux")
        && let Some(appimage) = std::env::var_os("APPIMAGE")
    {
        return Some(appimage.to_string_lossy().into_owned());
    }
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// The command line the OS runs at login.
pub fn command_line(exe: &str, hidden: bool) -> String {
    let args = if hidden { " --hidden" } else { "" };
    if cfg!(windows) {
        format!("\"{exe}\"{args}")
    } else {
        format!("{exe}{args}")
    }
}

/// The autostart desktop entry.
#[cfg(target_os = "linux")]
pub fn desktop_entry(exe: &str, hidden: bool) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName={APP_NAME}\nComment={APP_NAME}startup script\nExec={}\nStartupNotify=false\nTerminal=false\n",
        command_line(&exec_program(exe), hidden)
    )
}

#[cfg(target_os = "linux")]
fn exec_program(exe: &str) -> String {
    let reserved = |c: char| c.is_whitespace() || "\"'\\><~|&;$*?#()`%=".contains(c);
    if !exe.chars().any(reserved) {
        return exe.to_string();
    }
    let mut quoted = String::from("\"");
    for c in exe.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted.replace('\\', "\\\\")
}

/// Adds the login item (minimized or not) or removes it. Runs off the UI
/// thread (osascript can take a moment); errors are only logged.
pub fn apply(enabled: bool, minimized: bool) {
    if !packaged() || !available() {
        return;
    }
    std::thread::spawn(move || {
        let result = if enabled {
            enable(minimized)
        } else {
            disable()
        };
        if let Err(error) = result {
            log::error!("autoLaunch: {error}");
        }
    });
}

pub fn sync() {
    if !packaged() || !available() {
        return;
    }
    let prefs = super::prefs::get();
    if !super::prefs::flag(&prefs, "runAtStartup") {
        return;
    }
    let minimized = super::prefs::flag(&prefs, "startMinimized");
    std::thread::spawn(move || {
        if let Err(error) = ensure(minimized) {
            log::error!("autoLaunch: {error}");
        }
    });
}

#[cfg(windows)]
fn ensure(hidden: bool) -> std::io::Result<()> {
    enable(hidden)
}

#[cfg(target_os = "linux")]
fn ensure(hidden: bool) -> std::io::Result<()> {
    let exe = app_path().ok_or_else(|| std::io::Error::other("no executable path"))?;
    let file = autostart_file().ok_or_else(|| std::io::Error::other("no config dir"))?;
    if std::fs::read_to_string(file).ok().as_deref() == Some(desktop_entry(&exe, hidden).as_str()) {
        return Ok(());
    }
    enable(hidden)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn ensure(_hidden: bool) -> std::io::Result<()> {
    Ok(())
}

#[cfg(windows)]
fn enable(hidden: bool) -> std::io::Result<()> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let exe = app_path().ok_or_else(|| std::io::Error::other("no executable path"))?;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY)?;
    if legacy_neo_entry(&key, &exe)? {
        migrate_startup_approval(&hkcu)?;
    }
    let expected = command_line(&exe, hidden);
    if optional_registry_value(key.get_value::<String, _>(RUN_NAME))?.as_deref()
        != Some(expected.as_str())
    {
        key.set_value(RUN_NAME, &expected)?;
    }
    remove_legacy_entry(&key, &exe)
}

#[cfg(windows)]
fn disable() -> std::io::Result<()> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    let Some(key) = optional_registry_value(
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN_KEY, KEY_QUERY_VALUE | KEY_SET_VALUE),
    )?
    else {
        return Ok(());
    };
    optional_registry_value(key.delete_value(RUN_NAME))?;
    if let Some(exe) = app_path() {
        remove_legacy_entry(&key, &exe)?;
    }
    Ok(())
}

#[cfg(windows)]
fn optional_registry_value<T>(result: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match result {
        // a value that isn't there is already removed
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        other => other.map(Some),
    }
}

#[cfg(windows)]
fn legacy_neo_entry(key: &winreg::RegKey, exe: &str) -> std::io::Result<bool> {
    let command = optional_registry_value(key.get_value::<String, _>(APP_NAME))?;
    Ok(command
        .as_deref()
        .and_then(|command| command.strip_prefix('"')?.split_once('"'))
        .is_some_and(|(path, args)| {
            matches!(args, "" | " --hidden")
                && (path.eq_ignore_ascii_case(exe)
                    || std::path::Path::new(path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.eq_ignore_ascii_case("Hydra Neo.exe")))
        }))
}

#[cfg(windows)]
fn remove_legacy_entry(key: &winreg::RegKey, exe: &str) -> std::io::Result<()> {
    if legacy_neo_entry(key, exe)? {
        optional_registry_value(key.delete_value(APP_NAME))?;
    }
    Ok(())
}

#[cfg(windows)]
fn migrate_startup_approval(hkcu: &winreg::RegKey) -> std::io::Result<()> {
    use winreg::enums::{KEY_QUERY_VALUE, KEY_SET_VALUE};
    if let Some(key) = optional_registry_value(
        hkcu.open_subkey_with_flags(STARTUP_APPROVED_KEY, KEY_QUERY_VALUE | KEY_SET_VALUE),
    )? && optional_registry_value(key.get_raw_value(RUN_NAME))?.is_none()
        && let Some(approval) = optional_registry_value(key.get_raw_value(APP_NAME))?
    {
        key.set_raw_value(RUN_NAME, &approval)?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn autostart_file() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|d| d.join("autostart").join(format!("{APP_NAME}.desktop")))
}

#[cfg(target_os = "linux")]
fn enable(hidden: bool) -> std::io::Result<()> {
    let exe = app_path().ok_or_else(|| std::io::Error::other("no executable path"))?;
    let file = autostart_file().ok_or_else(|| std::io::Error::other("no config dir"))?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(file, desktop_entry(&exe, hidden))
}

#[cfg(target_os = "linux")]
fn disable() -> std::io::Result<()> {
    let Some(file) = autostart_file() else {
        return Ok(());
    };
    match std::fs::remove_file(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The .app bundle containing the executable, else the executable.
#[cfg(target_os = "macos")]
fn bundle_path() -> Option<String> {
    let exe = app_path()?;
    Some(match exe.find(".app/") {
        Some(end) => exe[..end + 4].to_string(),
        None => exe,
    })
}

#[cfg(target_os = "macos")]
fn osascript(script: &str) -> std::io::Result<()> {
    let status = hydra_core::process::command("osascript")
        .arg("-e")
        .arg(script)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "osascript exited with {status}"
        )))
    }
}

#[cfg(target_os = "macos")]
fn enable(hidden: bool) -> std::io::Result<()> {
    let path = bundle_path().ok_or_else(|| std::io::Error::other("no executable path"))?;
    // removed first: System Events adds a second item with the same name
    disable()?;
    let path = path.replace('\\', "\\\\").replace('"', "\\\"");
    osascript(&format!(
        "tell application \"System Events\" to make login item at end with properties {{path:\"{path}\", hidden:{hidden}, name:\"{APP_NAME}\"}}"
    ))
}

#[cfg(target_os = "macos")]
fn disable() -> std::io::Result<()> {
    osascript(&format!(
        "tell application \"System Events\" to delete (every login item whose name is \"{APP_NAME}\")"
    ))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn enable(_hidden: bool) -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn disable() -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::can_start_at_login;

    #[test]
    fn a_copy_with_its_own_data_is_no_login_item() {
        let with = |names: &[&str]| can_start_at_login(|name| names.contains(&name));
        assert!(with(&[]));
        assert!(!with(&["HYDRA_USER_DATA"]));
        assert!(!with(&["PORTABLE_EXECUTABLE_FILE"]));
        assert!(with(&["HYDRA_USER_DATA", "HYDRA_TEST_AUTO_LAUNCH"]));
    }
}

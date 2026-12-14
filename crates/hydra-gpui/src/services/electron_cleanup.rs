//! Removes the Electron app once this one runs in its place (Windows).
//!
//! Installing this app leaves the Electron app behind: its program folder,
//! its shortcuts, its "Installed apps" entry, a pending update that would
//! reinstall it, and its login item, so both apps could start with Windows.
//! Once, a minute after startup, this removes them, silently: no window and no
//! setup. It never touches the Electron app's data folder
//! (`%APPDATA%\hydralauncher`), which this app still reads.
//!
//! The steps are the ones the Electron app's uninstaller takes, without
//! running it: in silent mode it stops every process whose path starts with
//! its folder's, and `...\Programs\Hydra` is also how this app's own
//! `...\Programs\Hydra Neo` starts, so it would stop this app as well.
//!
//! Skipped while the Electron app runs (tried again at the next start), for an
//! install made for all users (under HKLM, not read here: removing it needs an
//! administrator) and in development builds. After three attempts that leave
//! it installed, it is never tried again (`electron-cleanup.json` in the data
//! folder).

/// Starts the cleanup on a background thread. Installed builds only; the
/// shortcuts' repair also runs for the `HYDRA_SHORTCUTS_PATH` fixture folder.
pub fn start() {
    #[cfg(windows)]
    {
        let installed = super::deeplink::installed();
        let fixture = std::env::var_os("HYDRA_SHORTCUTS_PATH").is_some_and(|v| !v.is_empty());
        if !installed && !fixture {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("electron-cleanup".into())
            .spawn(move || {
                windows_impl::repair_shortcuts();
                if !installed {
                    return;
                }
                std::thread::sleep(windows_impl::DELAY);
                windows_impl::run();
            });
        if let Err(error) = spawned {
            log::warn!("Electron app cleanup: couldn't start: {error}");
        }
    }
}

/// The program a command line runs: its first token, quoted or not.
#[cfg(any(windows, test))]
fn program(command: &str) -> Option<&str> {
    let command = command.trim_start();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?.0,
        None => command.split_whitespace().next()?,
    };
    (!program.is_empty()).then_some(program)
}

/// Whether `path` is `dir` or inside it, ignoring case (Windows paths).
#[cfg(any(windows, test))]
fn inside(path: &str, dir: &str) -> bool {
    let normalize = |text: &str| {
        text.replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    let (path, dir) = (normalize(path), normalize(dir));
    !dir.is_empty()
        && path
            .strip_prefix(&dir)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
}

/// The files Electron and its installer put beside `Hydra.exe` (Electron 30 to
/// 41), lowercase.
#[cfg(any(windows, test))]
const ELECTRON_FILES: [&str; 19] = [
    "hydra.exe",
    "uninstall hydra.exe",
    "chrome_100_percent.pak",
    "chrome_200_percent.pak",
    "resources.pak",
    "d3dcompiler_47.dll",
    "dxcompiler.dll",
    "dxil.dll",
    "ffmpeg.dll",
    "libegl.dll",
    "libglesv2.dll",
    "vk_swiftshader.dll",
    "vulkan-1.dll",
    "icudtl.dat",
    "snapshot_blob.bin",
    "v8_context_snapshot.bin",
    "vk_swiftshader_icd.json",
    "license.electron.txt",
    "licenses.chromium.html",
];

/// What any Electron release of Hydra put in `resources` (electron-builder.yml's
/// `extraResources` over its history, and the app itself), lowercase.
#[cfg(any(windows, test))]
const RESOURCES: [&str; 23] = [
    "app.asar",
    "app.asar.unpacked",
    "app-update.yml",
    "elevate.exe",
    "7z.dll",
    "7z.exe",
    "achievement.wav",
    "chat-message.wav",
    "windows.vbs",
    "hydra.vbs",
    "hydralauncher.vbs",
    "fastlist.exe",
    "aria2",
    "seeds",
    "hydra.db",
    "hydra-native",
    "hydra-python-rpc",
    "hydra-download-manager",
    "ludusavi",
    "legendary",
    "epic",
    "epic-prerequisite-runner.exe",
    "python-runner",
];

/// Whether `dir` holds only what the Electron app installs: its known files
/// beside `Hydra.exe`, `.pak` files in `locales` and its own entries in
/// `resources`. Its installer let the user pick any folder, so a folder that
/// holds anything else (other apps, games, the user's files) is never deleted.
#[cfg(any(windows, test))]
fn only_electron_files(dir: &std::path::Path) -> bool {
    // every entry passes `allowed(lowercase name, is a folder)`
    fn all_entries(dir: &std::path::Path, allowed: impl Fn(&str, bool) -> bool) -> bool {
        let Ok(mut entries) = std::fs::read_dir(dir) else {
            return false;
        };
        entries.all(|entry| {
            let Ok(entry) = entry else {
                return false;
            };
            let Ok(kind) = entry.file_type() else {
                return false;
            };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            (kind.is_dir() || kind.is_file()) && allowed(&name, kind.is_dir())
        })
    }
    let pak = |name: &str, folder: bool| !folder && name.ends_with(".pak");
    let dll = |name: &str, folder: bool| !folder && name.ends_with(".dll");
    dir.join("Hydra.exe").is_file()
        && dir.join("resources").join("app.asar").is_file()
        && all_entries(dir, |name, folder| match name {
            "locales" | "resources" | "swiftshader" => folder,
            _ => !folder && ELECTRON_FILES.contains(&name),
        })
        && all_entries(&dir.join("resources"), |name, _| RESOURCES.contains(&name))
        && (!dir.join("locales").exists() || all_entries(&dir.join("locales"), pak))
        && (!dir.join("swiftshader").exists() || all_entries(&dir.join("swiftshader"), dll))
}

#[cfg(windows)]
mod windows_impl {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use serde_json::{Value, json};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize, IBindCtx, IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_PublicDesktop, IShellItem, IShellLinkW,
        IStartMenuPinnedList, KF_FLAG_DEFAULT, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify,
        SHCreateItemFromParsingName, SHGetKnownFolderPath, ShellLink, StartMenuPin,
    };
    use windows::core::{GUID, HSTRING, Interface};
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};

    use super::{inside, only_electron_files, program};

    /// After startup, so the cleanup never competes with the first screens.
    pub(super) const DELAY: Duration = Duration::from_secs(60);
    const MAX_ATTEMPTS: u64 = 3;

    /// The Electron app's per-user keys. electron-builder derives the id from
    /// the appId `gg.hydralauncher.hydra`, so every release has the same one.
    const INSTALL_KEY: &str = r"Software\5c15b0c3-fe4f-5c4b-8f22-d37bfd0a3904";
    const UNINSTALL_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\5c15b0c3-fe4f-5c4b-8f22-d37bfd0a3904";
    const TASKBAR_PINS: &str = r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar";
    const SHORTCUT_NAME: &str = "Hydra";
    /// Where electron-updater keeps a downloaded update, which the Electron app
    /// installs when it quits.
    const UPDATER_FOLDER: &str = "hydralauncher-updater";
    /// The Electron app's login item (the auto-launch package, named after the
    /// app). This app's own login item has another name.
    const LOGIN_ITEM: &str = "Hydra";
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const STARTUP_APPROVED_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const STATE_FILE: &str = "electron-cleanup.json";
    /// The longest path Windows takes (with the `\\?\` prefix), in UTF-16 units:
    /// a shortcut's target fits in it.
    const LONG_PATH_CAPACITY: usize = 32_768;

    /// What the Electron app's install recorded about itself.
    struct Install {
        dir: PathBuf,
        shortcut_name: String,
        menu_directory: Option<String>,
    }

    pub(super) fn run() {
        let mut state = State::load();
        state.remove_leftover();
        let Some(install) = Install::find() else {
            return;
        };
        let dir = install.dir.to_string_lossy().into_owned();
        // never this app's own folder
        if std::env::current_exe().is_ok_and(|exe| inside(&exe.to_string_lossy(), &dir)) {
            log::warn!("Electron app cleanup: skipped, this app runs from its folder");
            return;
        }
        if state.attempts >= MAX_ATTEMPTS {
            return;
        }
        if running_from(&dir) {
            log::info!("Electron app cleanup: the Electron app is running, next start");
            return;
        }
        if install.dir.exists() && !only_electron_files(&install.dir) {
            log::warn!("Electron app cleanup: skipped, {dir} holds more than the Electron app");
            return;
        }
        state.attempts += 1;
        log::info!("Electron app cleanup: removing {dir}");

        // the program folder first: a file in use stops everything here, with
        // the app still whole
        let aside = install.dir.with_file_name(format!(
            "{}.removing-{}",
            install
                .dir
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            std::process::id()
        ));
        // recorded first: a later start finishes deleting it, whenever this
        // run stops
        state.leftover = Some(aside.clone());
        state.save();
        match std::fs::rename(&install.dir, &aside) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                state.leftover = None;
                state.save();
                log::warn!("Electron app cleanup: its folder is in use, next start: {error}");
                return;
            }
        }
        let com = Com::init();
        if com.is_some() {
            remove_shortcuts(&install, &dir);
        }
        drop(com);
        if let Err(error) = remove_login_item(&dir) {
            log::warn!("Electron app cleanup: login item: {error}");
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            remove_dir(&Path::new(&local).join(UPDATER_FOLDER));
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for key in [UNINSTALL_KEY, INSTALL_KEY] {
            if let Err(error) = hkcu.delete_subkey_all(key)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                log::warn!("Electron app cleanup: {key}: {error}");
            }
        }
        // the shell refreshes the icons of what was removed
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        if !aside.exists() || std::fs::remove_dir_all(&aside).is_ok() {
            state.leftover = None;
        }
        state.save();
        // toasts keep working without the shortcut that carried their app id,
        // and links open this app
        super::super::notify::register_identity();
        super::super::deeplink::register_protocol();
        log::info!("Electron app cleanup: removed");
    }

    impl Install {
        fn find() -> Option<Self> {
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            let install = hkcu
                .open_subkey_with_flags(INSTALL_KEY, KEY_QUERY_VALUE)
                .ok();
            let uninstall = hkcu
                .open_subkey_with_flags(UNINSTALL_KEY, KEY_QUERY_VALUE)
                .ok();
            let read = |key: &Option<RegKey>, name: &str| {
                key.as_ref()
                    .and_then(|key| key.get_value::<String, _>(name).ok())
                    .filter(|value| !value.trim().is_empty())
            };
            // the uninstaller sits in the program folder
            let dir = read(&install, "InstallLocation")
                .map(PathBuf::from)
                .or_else(|| {
                    let command = read(&uninstall, "UninstallString")?;
                    Some(Path::new(program(&command)?).parent()?.to_path_buf())
                })?;
            if !dir.is_absolute() || dir.parent().is_none() {
                log::warn!(
                    "Electron app cleanup: skipped, unexpected folder {}",
                    dir.display()
                );
                return None;
            }
            Some(Self {
                dir,
                shortcut_name: read(&install, "ShortcutName")
                    .unwrap_or_else(|| SHORTCUT_NAME.to_string()),
                menu_directory: read(&install, "MenuDirectory"),
            })
        }
    }

    /// Whether a program from the Electron app's folder is running.
    fn running_from(dir: &str) -> bool {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let mut system = match System::new() {
            Ok(system) => system,
            Err(error) => {
                log::warn!("sysinfo unavailable: {error}");
                return false;
            }
        };
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        system
            .processes()
            .values()
            .filter_map(|process| process.exe())
            .any(|exe| inside(&exe.to_string_lossy(), dir))
    }

    /// The desktop and Start menu shortcuts that start the Electron app, and
    /// their pins on the taskbar and Start. A shortcut of the same name that
    /// starts anything else stays.
    fn remove_shortcuts(install: &Install, dir: &str) {
        let name = format!("{}.lnk", install.shortcut_name);
        let mut shortcuts = Vec::new();
        if let Some(desktop) = known_folder(&FOLDERID_Desktop) {
            shortcuts.push(desktop.join(&name));
        }
        if let Some(programs) = known_folder(&FOLDERID_Programs) {
            match &install.menu_directory {
                Some(menu) => shortcuts.push(programs.join(menu).join(&name)),
                None => shortcuts.push(programs.join(&name)),
            }
        }
        let pins: Option<IStartMenuPinnedList> =
            unsafe { CoCreateInstance(&StartMenuPin, None, CLSCTX_INPROC_SERVER).ok() };
        for shortcut in shortcuts {
            let Some(target) = shortcut_target(&shortcut) else {
                continue;
            };
            if !inside(&target, dir) {
                continue;
            }
            if let Some(pins) = &pins {
                unpin(pins, &shortcut);
            }
            if let Err(error) = std::fs::remove_file(&shortcut) {
                log::warn!("Electron app cleanup: {}: {error}", shortcut.display());
            }
        }
        // pins made from the running app: the taskbar keeps a shortcut of
        // its own for each
        if let Some(pins) = &pins
            && let Some(app_data) = std::env::var_os("APPDATA")
            && let Ok(entries) = std::fs::read_dir(Path::new(&app_data).join(TASKBAR_PINS))
        {
            for path in entries.flatten().map(|entry| entry.path()) {
                if shortcut_target(&path).is_some_and(|target| inside(&target, dir)) {
                    unpin(pins, &path);
                }
            }
        }
        if let Some(menu) = &install.menu_directory
            && let Some(programs) = known_folder(&FOLDERID_Programs)
        {
            // only when empty
            let _ = std::fs::remove_dir(programs.join(menu));
        }
    }

    fn unpin(pins: &IStartMenuPinnedList, path: &Path) {
        let item: windows::core::Result<IShellItem> = unsafe {
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None::<&IBindCtx>)
        };
        if let Ok(item) = item {
            // fails when it isn't pinned
            let _ = unsafe { pins.RemoveFromList(&item) };
        }
    }

    fn shortcut_target(path: &Path) -> Option<String> {
        if !path.is_file() {
            return None;
        }
        unsafe {
            let shortcut: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let file: IPersistFile = shortcut.cast().ok()?;
            file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)
                .ok()?;
            let mut target = vec![0u16; LONG_PATH_CAPACITY];
            shortcut
                .GetPath(&mut target, std::ptr::null_mut(), 0)
                .ok()?;
            let end = target
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(target.len());
            Some(String::from_utf16_lossy(&target[..end]))
        }
    }

    /// Points the Electron app's game shortcuts (`Hydra.exe
    /// hydralauncher://run?...`) on the desktop and in the Start menu at this
    /// app, with the same link, keeping their names and icons. Only those that
    /// start the Electron app's `Hydra.exe` from its folder or from one that is
    /// gone: anything else stays.
    const START_MENU_SEARCH_DEPTH: u32 = 2;

    pub(super) fn repair_shortcuts() {
        let exe = hydra_core::steam_shortcuts::hydra_executable_path();
        if exe.is_empty() {
            return;
        }
        let mut folders = Vec::new();
        if let Some(electron) = Install::find().map(|install| install.dir) {
            folders.push(electron.to_string_lossy().into_owned());
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            folders.push(
                Path::new(&local)
                    .join("Programs")
                    .join("Hydra")
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        let Some(_com) = Com::init() else {
            return;
        };
        let mut roots = Vec::new();
        if let Some(fixture) = std::env::var_os("HYDRA_SHORTCUTS_PATH").filter(|v| !v.is_empty()) {
            let fixture = PathBuf::from(fixture);
            roots.push((fixture.join("Desktop"), 0));
            roots.push((
                fixture.join("Start Menu").join("Programs"),
                START_MENU_SEARCH_DEPTH,
            ));
        } else {
            roots.extend(known_folder(&FOLDERID_Desktop).map(|path| (path, 0)));
            roots.extend(known_folder(&FOLDERID_PublicDesktop).map(|path| (path, 0)));
            roots.extend(
                known_folder(&FOLDERID_Programs).map(|path| (path, START_MENU_SEARCH_DEPTH)),
            );
        }
        let mut repaired = 0;
        for (root, depth) in roots {
            for link in links_in(&root, depth) {
                match repoint(&link, &exe, &folders) {
                    Ok(true) => {
                        repaired += 1;
                        log::info!("Electron app cleanup: repointed {}", link.display());
                    }
                    Ok(false) => {}
                    Err(error) => log::warn!(
                        "Electron app cleanup: couldn't repoint {}: {error}",
                        link.display()
                    ),
                }
            }
        }
        if repaired > 0 {
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        }
    }

    fn links_in(dir: &Path, depth: u32) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut links = Vec::new();
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                if depth > 0 {
                    links.extend(links_in(&path, depth - 1));
                }
            } else if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"))
            {
                links.push(path);
            }
        }
        links
    }

    fn file_name(path: &str) -> String {
        path.rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_lowercase()
    }

    fn read_text(read: impl FnOnce(&mut [u16]) -> windows::core::Result<()>) -> Option<String> {
        let mut buffer = vec![0u16; LONG_PATH_CAPACITY];
        read(&mut buffer).ok()?;
        let end = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..end]))
    }

    /// Whether `link` was the Electron app's game shortcut and now starts
    /// `exe`.
    fn repoint(link: &Path, exe: &str, folders: &[String]) -> Result<bool, String> {
        let error = |error: windows::core::Error| error.to_string();
        unsafe {
            let shortcut: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(error)?;
            let file: IPersistFile = shortcut.cast().map_err(error)?;
            let wide = HSTRING::from(link.as_os_str());
            if file.Load(&wide, STGM_READ).is_err() {
                return Ok(false);
            }
            let Some(target) =
                read_text(|buffer| shortcut.GetPath(buffer, std::ptr::null_mut(), 0))
            else {
                return Ok(false);
            };
            let arguments = read_text(|buffer| shortcut.GetArguments(buffer)).unwrap_or_default();
            let link_argument = arguments
                .trim()
                .trim_matches('"')
                .to_lowercase()
                .starts_with("hydralauncher://");
            let electron = file_name(&target) == "hydra.exe"
                && (folders.iter().any(|dir| inside(&target, dir)) || !Path::new(&target).exists());
            if !link_argument || !electron || target.eq_ignore_ascii_case(exe) {
                return Ok(false);
            }
            let mut icon_index = 0;
            let icon = read_text(|buffer| shortcut.GetIconLocation(buffer, &mut icon_index))
                .unwrap_or_default();
            shortcut.SetPath(&HSTRING::from(exe)).map_err(error)?;
            if let Some(directory) = Path::new(exe).parent() {
                shortcut
                    .SetWorkingDirectory(&HSTRING::from(directory.as_os_str()))
                    .map_err(error)?;
            }
            if file_name(&icon) == "hydra.exe" {
                shortcut
                    .SetIconLocation(&HSTRING::from(exe), 0)
                    .map_err(error)?;
            }
            file.Save(&wide, true).map_err(error)?;
        }
        Ok(true)
    }

    fn known_folder(id: &GUID) -> Option<PathBuf> {
        unsafe {
            let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let text = path.to_string().ok();
            CoTaskMemFree(Some(path.as_ptr().cast()));
            text.map(PathBuf::from)
        }
    }

    /// The Electron app's login item, when it starts the Electron app.
    fn remove_login_item(dir: &str) -> std::io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(run) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_QUERY_VALUE | KEY_SET_VALUE) else {
            return Ok(());
        };
        let Ok(command) = run.get_value::<String, _>(LOGIN_ITEM) else {
            return Ok(());
        };
        if !program(&command).is_some_and(|path| inside(path, dir)) {
            return Ok(());
        }
        run.delete_value(LOGIN_ITEM)?;
        if let Ok(approved) =
            hkcu.open_subkey_with_flags(STARTUP_APPROVED_KEY, KEY_QUERY_VALUE | KEY_SET_VALUE)
        {
            let _ = approved.delete_value(LOGIN_ITEM);
        }
        Ok(())
    }

    fn remove_dir(path: &Path) {
        if let Err(error) = std::fs::remove_dir_all(path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            log::warn!("Electron app cleanup: {}: {error}", path.display());
        }
    }

    /// COM on this thread, for the shell's shortcuts and pins.
    struct Com;

    impl Com {
        fn init() -> Option<Self> {
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
                .is_ok()
                .then_some(Self)
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    /// The attempts so far, and a folder that couldn't be deleted at once.
    #[derive(Default)]
    struct State {
        attempts: u64,
        leftover: Option<PathBuf>,
    }

    impl State {
        fn path() -> Option<PathBuf> {
            hydra_db::paths::native_user_data().map(|dir| dir.join(STATE_FILE))
        }

        fn load() -> Self {
            let Some(state) = Self::path()
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            else {
                return Self::default();
            };
            Self {
                attempts: state["attempts"].as_u64().unwrap_or(0),
                leftover: state["leftover"].as_str().map(PathBuf::from),
            }
        }

        fn save(&self) {
            let Some(path) = Self::path() else {
                return;
            };
            let text = json!({
                "attempts": self.attempts,
                "leftover": self.leftover.as_ref().map(|path| path.to_string_lossy()),
            })
            .to_string();
            if let Err(error) = std::fs::write(&path, text) {
                log::warn!(
                    "Electron app cleanup: couldn't save {}: {error}",
                    path.display()
                );
            }
        }

        /// The folder an earlier run moved aside but couldn't delete.
        fn remove_leftover(&mut self) {
            let Some(leftover) = &self.leftover else {
                return;
            };
            // only ever one this cleanup made
            let ours = leftover
                .file_name()
                .is_some_and(|name| name.to_string_lossy().contains(".removing-"));
            if ours && std::fs::remove_dir_all(leftover).is_err() && leftover.exists() {
                return;
            }
            self.leftover = None;
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{inside, only_electron_files, program};

    #[test]
    fn program_reads_the_first_token() {
        assert_eq!(
            program(
                r#""C:\Users\a\AppData\Local\Programs\Hydra\Uninstall Hydra.exe" /currentuser"#
            ),
            Some(r"C:\Users\a\AppData\Local\Programs\Hydra\Uninstall Hydra.exe")
        );
        assert_eq!(
            program(r#""C:\Programs\Hydra\Hydra.exe" --hidden"#),
            Some(r"C:\Programs\Hydra\Hydra.exe")
        );
        assert_eq!(
            program(r"C:\Hydra\Hydra.exe --hidden"),
            Some(r"C:\Hydra\Hydra.exe")
        );
        assert_eq!(program(r#""C:\unterminated"#), None);
        assert_eq!(program(r#""" /S"#), None);
        assert_eq!(program("   "), None);
    }

    #[test]
    fn inside_matches_whole_folders_ignoring_case() {
        let dir = r"C:\Users\a\AppData\Local\Programs\Hydra";
        assert!(inside(
            r"c:\users\a\appdata\local\programs\hydra\Hydra.exe",
            dir
        ));
        assert!(inside(dir, dir));
        assert!(inside(r"C:\Users\a\AppData\Local\Programs\Hydra\", dir));
        assert!(inside(
            r"C:/Users/a/AppData/Local/Programs/Hydra/Hydra.exe",
            dir
        ));
        // this app's own folder starts with the same text
        assert!(!inside(
            r"C:\Users\a\AppData\Local\Programs\Hydra Neo\Hydra Neo.exe",
            dir
        ));
        assert!(!inside(r"C:\Hydra.exe", dir));
        assert!(!inside(r"C:\anything", ""));
    }

    #[test]
    fn only_electron_files_refuses_folders_shared_with_other_files() {
        let root =
            std::env::temp_dir().join(format!("hydra-electron-cleanup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("Hydra");
        let write = |path: &str| {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        };
        for file in [
            "Hydra.exe",
            "Uninstall Hydra.exe",
            "ffmpeg.dll",
            "resources.pak",
            "LICENSE.electron.txt",
            "locales/en-US.pak",
            "resources/7z.exe",
            "resources/legendary/legendary.exe",
        ] {
            write(file);
        }
        // not the app yet: no app.asar
        assert!(!only_electron_files(&dir));
        write("resources/app.asar");
        assert!(only_electron_files(&dir));

        // anything else, anywhere, keeps the folder
        for (path, folder) in [
            ("Some Game", true),
            ("notes.txt", false),
            ("other-tool.exe", false),
            ("settings.json", false),
            ("resources/my-file.txt", false),
            ("locales/readme.txt", false),
            ("locales/nested", true),
        ] {
            let full = dir.join(path);
            if folder {
                std::fs::create_dir(&full).unwrap();
            } else {
                std::fs::write(&full, b"").unwrap();
            }
            assert!(!only_electron_files(&dir), "{path}");
            if folder {
                std::fs::remove_dir(&full).unwrap();
            } else {
                std::fs::remove_file(&full).unwrap();
            }
        }
        assert!(only_electron_files(&dir));

        // no Hydra.exe: another app
        std::fs::remove_file(dir.join("Hydra.exe")).unwrap();
        assert!(!only_electron_files(&dir));
        assert!(!only_electron_files(&root.join("missing")));
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(windows)]
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde_json::{Map, Value};

pub const HOOK_LIBRARY: &str = "hydra_achievement_hook.dll";
pub const HOOK_LIBRARY_X86: &str = "hydra_achievement_hook32.dll";
pub const X64_TARGETS: [&str; 4] = ["rdr2.exe", "gta5.exe", "gta5_enhanced.exe", "rdr.exe"];
pub const X86_TARGETS: [&str; 2] = ["gtaiv.exe", "maxpayne3.exe"];
pub const TARGETS: [&str; 6] = [
    "rdr2.exe",
    "gta5.exe",
    "gta5_enhanced.exe",
    "rdr.exe",
    "gtaiv.exe",
    "maxpayne3.exe",
];
#[cfg(windows)]
const APP_IDS: [(&str, &str); 6] = [
    ("rdr2.exe", "1174180"),
    ("gta5.exe", "271590"),
    ("gta5_enhanced.exe", "3240220"),
    ("rdr.exe", "2668510"),
    ("gtaiv.exe", "12210"),
    ("maxpayne3.exe", "204100"),
];
const STORE_COPIES_VARIABLE: &str = "HYDRA_ACHIEVEMENT_HOOK_STORE_COPIES";
pub const ENABLED_FIELD: &str = "achievementHookEnabled";

pub const LOGS_VARIABLE: &str = "HYDRA_HOOK_LOGS";
const EPIC_MANIFESTS: &str = ".egstore";
const EPIC_MANIFEST_DEPTH: usize = 3;
const GTA5_TARGETS: [&str; 2] = ["gta5.exe", "gta5_enhanced.exe"];
const ONLINE_ONLY_ANTI_CHEAT: &str = "BattlEye";

type AntiCheatKey = (PathBuf, Vec<PathBuf>);

static ANTI_CHEAT: LazyLock<Mutex<HashMap<AntiCheatKey, bool>>> = LazyLock::new(Default::default);
#[cfg(windows)]
const UNINSTALL_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
pub(crate) const ROCKSTAR_UNINSTALLER: &str = r"rockstar games\launcher\uninstall.exe";
#[cfg(windows)]
const UNINSTALL_NAME_UNITS: usize = 256;
#[cfg(windows)]
const LOGS_POINTER: &str = "logs-folder.txt";

pub fn logs_folder() -> Option<PathBuf> {
    hydra_core::logger::logs_dir().map(Path::to_path_buf)
}

#[cfg(windows)]
fn point_logs() {
    let (Some(logs), Some(local)) = (logs_folder(), std::env::var_os("LOCALAPPDATA")) else {
        return;
    };
    let folder = PathBuf::from(local)
        .join("hydra-neo")
        .join("achievement-hook");
    let path = folder.join(LOGS_POINTER);
    let text = logs.to_string_lossy();
    if std::fs::read_to_string(&path).is_ok_and(|current| current == text) {
        return;
    }
    if let Err(error) =
        std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, text.as_bytes()))
    {
        log::warn!(
            "Achievement hook: could not point its log at {}: {error}",
            logs.display()
        );
    }
}

pub fn enabled_for(game: Option<&Map<String, Value>>) -> bool {
    game.and_then(|game| game.get(ENABLED_FIELD))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

pub fn applies_to(game: &Map<String, Value>) -> bool {
    let Some(executable) = game
        .get("executablePath")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .map(Path::new)
    else {
        return false;
    };
    let named = executable.file_name().is_some_and(|name| {
        TARGETS
            .iter()
            .any(|target| name.to_string_lossy().eq_ignore_ascii_case(target))
    });
    named
        || executable
            .parent()
            .is_some_and(|folder| TARGETS.iter().any(|target| has_file(folder, target)))
}

pub fn store_copies_allowed() -> bool {
    std::env::var_os(STORE_COPIES_VARIABLE).is_some_and(|value| value == "1")
}

pub fn eligible(
    key: &str,
    game: Option<&Map<String, Value>>,
    detection: &Option<(PathBuf, Vec<PathBuf>)>,
    through_steam: bool,
    prefix: Option<&Path>,
) -> Option<PathBuf> {
    let (resolved, roots) = detection.as_ref()?;
    let root = install_root(resolved, roots);
    if !TARGETS.iter().any(|name| has_file(&root, name)) {
        return None;
    }
    if let Some(reason) = skip_reason(resolved, game, through_steam, prefix, roots) {
        log::info!("Achievement hook skipped for {key}: {reason}");
        return None;
    }
    Some(root)
}

fn install_root(executable: &Path, roots: &[PathBuf]) -> PathBuf {
    roots
        .iter()
        .filter(|root| executable.starts_with(root))
        .min_by_key(|root| root.components().count())
        .cloned()
        .or_else(|| executable.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

pub(crate) fn has_file(folder: &Path, name: &str) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(name)
                && entry.file_type().is_ok_and(|kind| kind.is_file())
        })
    })
}

fn skip_reason(
    executable: &Path,
    game: Option<&Map<String, Value>>,
    through_steam: bool,
    prefix: Option<&Path>,
    roots: &[PathBuf],
) -> Option<&'static str> {
    if !enabled_for(game) {
        return Some("turned off in the game's settings");
    }
    if store_copies_allowed() {
        log::info!("Achievement hook: store copies allowed by {STORE_COPIES_VARIABLE}");
        return None;
    }
    if through_steam {
        return Some("launched through Steam");
    }
    if anti_cheat(executable, roots) {
        return Some("the game ships anti-cheat files");
    }
    store_copy(executable, game, prefix)
}

fn anti_cheat(executable: &Path, roots: &[PathBuf]) -> bool {
    let key = (executable.to_path_buf(), roots.to_vec());
    if let Some(known) = ANTI_CHEAT
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&key)
    {
        return *known;
    }
    let product = match crate::anticheat::detect(executable, roots) {
        Some(ONLINE_ONLY_ANTI_CHEAT) if is_gta5(executable) => {
            let other =
                crate::anticheat::detect_except(executable, roots, Some(ONLINE_ONLY_ANTI_CHEAT));
            if other.is_none() {
                log::info!(
                    "Achievement hook: {} ships {ONLINE_ONLY_ANTI_CHEAT}, allowed for GTA V; its detours turn off when Online starts",
                    executable.display()
                );
            }
            other
        }
        product => product,
    };
    if let Some(product) = product {
        log::info!("Achievement hook: {} ships {product}", executable.display());
    }
    let found = product.is_some();
    ANTI_CHEAT
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(key, found);
    found
}

fn is_gta5(executable: &Path) -> bool {
    GTA5_TARGETS.iter().any(|target| {
        executable
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(target))
            || executable
                .parent()
                .is_some_and(|folder| has_file(folder, target))
    })
}

pub fn store_copy(
    executable: &Path,
    game: Option<&Map<String, Value>>,
    prefix: Option<&Path>,
) -> Option<&'static str> {
    if game.and_then(|game| game.get("hasActiveSteamImport")) == Some(&Value::Bool(true)) {
        return Some("imported from Steam");
    }
    let normalized = executable
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('\\', "/");
    if normalized.contains("/steamapps/common/") {
        return Some("Steam install");
    }
    if game.and_then(|game| game.get("hasActiveEpicImport")) == Some(&Value::Bool(true)) {
        return Some("imported from Epic");
    }
    if executable
        .ancestors()
        .skip(1)
        .take(EPIC_MANIFEST_DEPTH)
        .any(|folder| folder.join(EPIC_MANIFESTS).is_dir())
    {
        return Some("Epic Games Store install");
    }
    if crate::store_copies::launcher_install(executable) {
        return Some("Heroic or Legendary install");
    }
    if crate::store_copies::galaxy_in_prefix(executable, prefix) {
        return Some("GOG Galaxy install");
    }
    #[cfg(windows)]
    if rockstar::installed_by_launcher(executable) {
        return Some("Rockstar Games Launcher install");
    }
    if crate::store_copies::rockstar_install(executable, prefix) {
        return Some("Rockstar Games Launcher install");
    }
    #[cfg(windows)]
    if crate::galaxy::installed_by_galaxy(executable) {
        return Some("GOG Galaxy install");
    }
    None
}

#[cfg(windows)]
mod rockstar {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{LazyLock, Mutex};

    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, RRF_RT_REG_SZ,
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
    };

    use super::{ROCKSTAR_UNINSTALLER, UNINSTALL_KEY, UNINSTALL_NAME_UNITS, folded, inside};

    static CHECKED: LazyLock<Mutex<HashMap<PathBuf, bool>>> = LazyLock::new(Default::default);

    pub(super) fn installed_by_launcher(executable: &Path) -> bool {
        if let Some(known) = CHECKED
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(executable)
        {
            return *known;
        }
        let path = folded(executable);
        let found = launcher_locations()
            .iter()
            .any(|location| inside(&path, location));
        if found {
            log::info!(
                "Achievement hook: {} belongs to a Rockstar Games Launcher install",
                executable.display()
            );
        }
        CHECKED
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(executable.to_path_buf(), found);
        found
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn launcher_locations() -> Vec<String> {
        let mut locations = Vec::new();
        let path = wide(UNINSTALL_KEY);
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let mut key: HKEY = std::ptr::null_mut();
            let opened = unsafe {
                RegOpenKeyExW(
                    HKEY_LOCAL_MACHINE,
                    path.as_ptr(),
                    0,
                    KEY_READ | view,
                    &mut key,
                )
            };
            if opened != ERROR_SUCCESS {
                continue;
            }
            let mut index = 0;
            loop {
                let mut name = [0u16; UNINSTALL_NAME_UNITS];
                let mut length = name.len() as u32;
                let status = unsafe {
                    RegEnumKeyExW(
                        key,
                        index,
                        name.as_mut_ptr(),
                        &mut length,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                if status != ERROR_SUCCESS {
                    break;
                }
                index += 1;
                let subkey: Vec<u16> = name[..length as usize]
                    .iter()
                    .copied()
                    .chain(Some(0))
                    .collect();
                let from_launcher = text(key, &subkey, "UninstallString").is_some_and(|command| {
                    command.to_ascii_lowercase().contains(ROCKSTAR_UNINSTALLER)
                });
                if !from_launcher {
                    continue;
                }
                if let Some(location) = text(key, &subkey, "InstallLocation")
                    .map(|location| location.trim().trim_matches('"').to_string())
                    .filter(|location| !location.is_empty())
                {
                    locations.push(folded(Path::new(&location)));
                }
            }
            unsafe {
                RegCloseKey(key);
            }
        }
        locations
    }

    fn text(key: HKEY, subkey: &[u16], value: &str) -> Option<String> {
        let value = wide(value);
        let mut size: u32 = 0;
        let probed = unsafe {
            RegGetValueW(
                key,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if probed != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        let read = unsafe {
            RegGetValueW(
                key,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if read != ERROR_SUCCESS {
            return None;
        }
        let length = buffer
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..length]))
    }
}

#[cfg(windows)]
fn folded(path: &Path) -> String {
    let text = path
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    let text = text
        .strip_prefix(r"\\?\")
        .map(str::to_string)
        .unwrap_or(text);
    text.trim_end_matches('\\').to_string()
}

#[cfg(windows)]
fn inside(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('\\'))
}

#[cfg(windows)]
fn owns(game: &Map<String, Value>, app_id: &str, folder: &str) -> bool {
    if game.get("isDeleted").and_then(Value::as_bool) != Some(false) {
        return false;
    }
    if game.get("objectId").and_then(Value::as_str) == Some(app_id) {
        return true;
    }
    game.get("executablePath")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .and_then(|path| Path::new(path).parent())
        .map(folded)
        .is_some_and(|game_folder| inside(folder, &game_folder) || inside(&game_folder, folder))
}

#[cfg(windows)]
fn running_target<'a>(
    executable: &Path,
    games: &'a BTreeMap<String, Map<String, Value>>,
) -> Option<(&'a str, &'a Map<String, Value>)> {
    let name = executable
        .file_name()?
        .to_string_lossy()
        .to_ascii_lowercase();
    let (_, app_id) = APP_IDS.iter().find(|(target, _)| *target == name)?;
    let folder = folded(executable.parent()?);
    games
        .iter()
        .find(|(_, game)| owns(game, app_id, &folder))
        .map(|(key, game)| (key.as_str(), game))
}

#[cfg(windows)]
pub fn attach_running(
    processes: &[crate::processes::ProcessInfo],
    games: &BTreeMap<String, Map<String, Value>>,
) -> bool {
    let mut has_target = false;
    for process in processes {
        let Some(executable) = process.exe.as_deref().map(Path::new) else {
            continue;
        };
        let Some((key, game)) = running_target(executable, games) else {
            continue;
        };
        has_target = true;
        if injector::watching(key)
            || skip_reason(executable, Some(game), false, None, &[]).is_some()
        {
            continue;
        }
        let Some(folder) = executable.parent() else {
            continue;
        };
        log::info!(
            "Achievement hook for {key}: {} started outside Hydra",
            executable.display()
        );
        injector::start(key, folder.to_path_buf());
    }
    has_target
}

#[cfg(windows)]
pub use injector::start;

#[cfg(windows)]
mod injector {
    use std::collections::{HashMap, HashSet};
    use std::path::Path;
    use std::sync::{LazyLock, Mutex};
    use std::time::{Duration, Instant};

    use hydra_overlay_host::{
        InjectError, PendingLoad, ProcessState, inspect, inspect_x86, is_x86, stage,
        start_remote_load, start_remote_load_x86,
    };
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    use super::{HOOK_LIBRARY, HOOK_LIBRARY_X86, TARGETS};

    const POLL: Duration = Duration::from_secs(3);
    const FIRST_PROCESS_TIMEOUT: Duration = Duration::from_secs(15 * 60);
    const GONE_TIMEOUT: Duration = Duration::from_secs(120);
    const LOAD_TIMEOUT: Duration = Duration::from_secs(30);
    const INJECT_DELAY: Duration = Duration::from_secs(5);

    static WATCHING: LazyLock<Mutex<HashSet<String>>> =
        LazyLock::new(|| Mutex::new(HashSet::new()));

    pub fn start(key: &str, root: std::path::PathBuf) {
        let key = key.to_string();
        let added = WATCHING
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(key.clone());
        if !added {
            log::info!("Achievement hook for {key}: already watching");
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("achievement-hook".into())
            .spawn({
                let key = key.clone();
                move || {
                    watch(&key, &root);
                    forget(&key);
                }
            });
        if spawned.is_err() {
            forget(&key);
        }
    }

    pub(super) fn watching(key: &str) -> bool {
        WATCHING
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains(key)
    }

    fn forget(key: &str) {
        WATCHING
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(key);
    }

    fn plain(path: &Path) -> String {
        let text = path.to_string_lossy().replace('/', "\\");
        let text = match text.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => text
                .strip_prefix(r"\\?\")
                .map(str::to_string)
                .unwrap_or(text),
        };
        text.to_ascii_lowercase()
    }

    fn watch(key: &str, root: &Path) {
        let mut root_text = plain(root);
        if !root_text.ends_with('\\') {
            root_text.push('\\');
        }
        let started = Instant::now();
        let mut system = match System::new() {
            Ok(system) => system,
            Err(error) => {
                log::warn!("sysinfo unavailable: {error}");
                return;
            }
        };
        let mut handled: HashSet<u32> = HashSet::new();
        let mut first_seen: HashMap<u32, Instant> = HashMap::new();
        let mut last_alive: Option<Instant> = None;
        loop {
            system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
            );
            handled.retain(|pid| system.process(sysinfo::Pid::from_u32(*pid)).is_some());
            first_seen.retain(|pid, _| system.process(sysinfo::Pid::from_u32(*pid)).is_some());
            let targets: Vec<u32> = system
                .processes()
                .iter()
                .filter(|(pid, _)| !handled.contains(&pid.as_u32()))
                .filter_map(|(pid, process)| {
                    let exe = process.exe()?;
                    let name = exe.file_name()?.to_string_lossy().to_ascii_lowercase();
                    let inside = plain(exe).starts_with(&root_text);
                    (inside && TARGETS.contains(&name.as_str())).then_some(pid.as_u32())
                })
                .collect();
            let now = Instant::now();
            let candidates: Vec<u32> = targets
                .into_iter()
                .filter(|pid| {
                    now.duration_since(*first_seen.entry(*pid).or_insert(now)) >= INJECT_DELAY
                })
                .collect();
            if !first_seen.is_empty() {
                last_alive = Some(now);
            }
            for pid in candidates {
                if load(key, pid) {
                    handled.insert(pid);
                }
            }
            if !handled.is_empty() {
                last_alive = Some(Instant::now());
            }
            let idle_since = last_alive.unwrap_or(started);
            let limit = if last_alive.is_some() {
                GONE_TIMEOUT
            } else {
                FIRST_PROCESS_TIMEOUT
            };
            if idle_since.elapsed() > limit {
                if last_alive.is_none() {
                    log::info!("Achievement hook for {key}: no game process appeared");
                }
                return;
            }
            std::thread::sleep(POLL);
        }
    }

    struct Flavor {
        library: &'static str,
        inspect: fn(u32, &str) -> Result<ProcessState, InjectError>,
        start: fn(u32, &Path) -> Result<PendingLoad, InjectError>,
    }

    const X64: Flavor = Flavor {
        library: HOOK_LIBRARY,
        inspect,
        start: start_remote_load,
    };

    const X86: Flavor = Flavor {
        library: HOOK_LIBRARY_X86,
        inspect: inspect_x86,
        start: start_remote_load_x86,
    };

    fn flavor(pid: u32) -> Result<&'static Flavor, InjectError> {
        Ok(if is_x86(pid)? { &X86 } else { &X64 })
    }

    fn load(key: &str, pid: u32) -> bool {
        let checked =
            flavor(pid).and_then(|flavor| Ok((flavor, (flavor.inspect)(pid, flavor.library)?)));
        let (flavor, state) = match checked {
            Ok(checked) => checked,
            Err(error) => {
                log::info!("Achievement hook for {key} (pid {pid}) not loaded: {error}");
                return true;
            }
        };
        if state.loaded {
            return true;
        }
        if !state.ready {
            return false;
        }
        super::point_logs();
        let pending = stage(flavor.library)
            .map_err(|error| error.to_string())
            .and_then(|library| (flavor.start)(pid, &library).map_err(|error| error.to_string()));
        match pending {
            Ok(pending) => finish(key, pid, flavor, pending),
            Err(error) => log::info!("Achievement hook for {key} (pid {pid}) not loaded: {error}"),
        }
        true
    }

    fn finish(key: &str, pid: u32, flavor: &Flavor, mut pending: PendingLoad) {
        let started = Instant::now();
        while started.elapsed() < LOAD_TIMEOUT {
            if pending.poll().is_some() {
                let loaded = (flavor.inspect)(pid, flavor.library).is_ok_and(|state| state.loaded);
                log::info!(
                    "Achievement hook for {key} (pid {pid}) {}",
                    if loaded { "loaded" } else { "was refused" }
                );
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        log::info!("Achievement hook for {key} (pid {pid}) is still loading");
    }
}

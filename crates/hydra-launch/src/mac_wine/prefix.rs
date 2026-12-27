//! A game's Wine prefix: made and updated by itself, kept to its own folder
//! and shared on disk with the runtime.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::fixes::{RegistryValue, quoted};
use super::processes;
use super::{Error, Wine};

/// Hydra's record inside a prefix it made. A folder without it that isn't
/// empty is somebody else's and is never touched.
const RECORD_FILE: &str = "hydra-prefix.json";
const BOOT_TIMEOUT: Duration = Duration::from_secs(180);
const NO_CRASH_DIALOG: [&str; 10] = [
    "reg",
    "add",
    r"HKCU\Software\Wine\WineDbg",
    "/v",
    "ShowCrashDialog",
    "/t",
    "REG_DWORD",
    "/d",
    "0",
    "/f",
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    /// The runtime build that last set the prefix up; "" while that runs.
    runtime: String,
    /// Wine's Retina mode is on.
    #[serde(default)]
    retina: bool,
    /// The registry values that the game's fixes set.
    #[serde(default)]
    registry: Vec<Written>,
}

/// A registry value Hydra wrote for a fix, to take it back later. The data is
/// as in a .reg file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Written {
    key: String,
    name: String,
    data: String,
    /// What was there; None for nothing.
    before: Option<String>,
}

impl Written {
    fn is(&self, key: &str, name: &str) -> bool {
        self.key.eq_ignore_ascii_case(key) && self.name.eq_ignore_ascii_case(name)
    }
}

fn read_record(prefix: &Path) -> Option<Record> {
    serde_json::from_slice(&std::fs::read(prefix.join(RECORD_FILE)).ok()?).ok()
}

fn write_record(prefix: &Path, record: &Record) -> std::io::Result<()> {
    let partial = prefix.join(format!("{RECORD_FILE}.new"));
    std::fs::write(&partial, serde_json::to_vec_pretty(record)?)?;
    std::fs::rename(partial, prefix.join(RECORD_FILE))
}

/// Whether Hydra may use the folder: it made it, or there is nothing in it.
pub fn is_ours(prefix: &Path) -> bool {
    if prefix.join(RECORD_FILE).is_file() {
        return true;
    }
    match std::fs::read_dir(prefix) {
        Ok(mut entries) => entries.next().is_none(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// The prefixes something is being started, closed or cleaned up in.
static BUSY: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
static FREED: Condvar = Condvar::new();

/// Holds a prefix; the next one waits until it is dropped.
pub(super) struct Busy(PathBuf);

pub(super) fn lock(prefix: &Path) -> Busy {
    let mut busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    while !busy
        .get_or_insert_with(HashSet::new)
        .insert(prefix.to_path_buf())
    {
        busy = FREED.wait(busy).unwrap_or_else(|e| e.into_inner());
    }
    Busy(prefix.to_path_buf())
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(busy) = BUSY.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            busy.remove(&self.0);
        }
        FREED.notify_all();
    }
}

/// With the prefix locked: creates it, or updates it for another runtime.
/// `on_work` runs when that takes a while.
pub fn prepare(wine: &Wine, runtime_id: &str, on_work: impl FnOnce()) -> Result<(), Error> {
    let prefix = &wine.prefix;
    if !is_ours(prefix) {
        return Err(Error::ForeignPrefix(prefix.clone()));
    }
    let failed = |what: &str, error: &dyn std::fmt::Display| {
        Error::Prefix(format!("{what} ({}): {error}", prefix.display()))
    };
    std::fs::create_dir_all(prefix).map_err(|e| failed("create", &e))?;
    let mut record = read_record(prefix).unwrap_or_default();
    if record.runtime == runtime_id && hydra_core::wine::validate_prefix(prefix) {
        return Ok(());
    }
    // Another program of the prefix is open (an installer, a second launcher):
    // its DLLs must not be replaced under it. The next launch does it.
    let list = crate::processes::list();
    if processes::in_prefix(&list, prefix)
        .iter()
        .any(|p| !p.system)
    {
        if record.runtime.is_empty() {
            return Err(failed("prepare", &"a program is still running in it"));
        }
        log::warn!("[mac_wine] {} is in use, not updating it", prefix.display());
        return Ok(());
    }
    on_work();
    super::stop_server(prefix);
    let started = Instant::now();
    record.runtime = String::new();
    write_record(prefix, &record).map_err(|e| failed("record", &e))?;
    make_writable(prefix).map_err(|e| failed("files", &e))?;
    wine.run_to_end(&["wineboot", "-u"], BOOT_TIMEOUT)
        .map_err(|e| failed("wineboot", &e))?;
    // a crashed game must not leave a dialog open behind Hydra
    wine.run_to_end(&NO_CRASH_DIALOG, BOOT_TIMEOUT)
        .map_err(|e| failed("reg", &e))?;
    // the registry is on disk once the server has ended
    super::stop_server(prefix);
    if !hydra_core::wine::validate_prefix(prefix) {
        return Err(failed("wineboot", &"the prefix is incomplete"));
    }
    keep_user_folders_inside(prefix).map_err(|e| failed("user folders", &e))?;
    share_with_runtime(prefix, &wine.root);
    record.runtime = runtime_id.to_string();
    write_record(prefix, &record).map_err(|e| failed("record", &e))?;
    log::info!(
        "[mac_wine] prepared {} in {} ms",
        prefix.display(),
        started.elapsed().as_millis()
    );
    Ok(())
}

/// With the prefix locked: whether programs see every pixel of a Retina
/// display. It is one setting for all of the prefix, read when a session
/// starts, so it waits while a program runs. The game starts either way.
pub(super) fn set_retina(wine: &Wine, on: bool) {
    let prefix = &wine.prefix;
    let mut record = read_record(prefix).unwrap_or_default();
    if record.retina == on {
        return;
    }
    let list = crate::processes::list();
    if processes::in_prefix(&list, prefix)
        .iter()
        .any(|p| !p.system)
    {
        log::warn!(
            "[mac_wine] {} is in use, Retina mode stays",
            prefix.display()
        );
        return;
    }
    let key = r"HKCU\Software\Wine\Mac Driver";
    let value = if on { "y" } else { "n" };
    let set = ["reg", "add", key, "/v", "RetinaMode", "/d", value, "/f"];
    record.retina = on;
    let result = wine.run_to_end(&set, BOOT_TIMEOUT);
    super::stop_server(prefix);
    let result = result.and_then(|()| write_record(prefix, &record).map_err(|e| e.to_string()));
    match result {
        Ok(()) => log::info!("[mac_wine] Retina mode in {}: {on}", prefix.display()),
        Err(error) => log::warn!("[mac_wine] Retina mode: {error}"),
    }
}

/// The value in one of the files Wine keeps the registry in, which look like
/// .reg files. An error when a .reg file couldn't bring it back.
fn registry_value(prefix: &Path, key: &str, name: &str) -> Result<Option<String>, String> {
    let (root, path) = key.split_once('\\').ok_or("no path in the key")?;
    let file = prefix.join(match root {
        "HKCU" => "user.reg",
        "HKLM" => "system.reg",
        _ => return Err(format!("{root} isn't supported")),
    });
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let section = format!("[{}]", path.replace('\\', "\\\\")).to_ascii_lowercase();
    let name = format!("{}=", quoted(name)).to_ascii_lowercase();
    let mut inside = false;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.starts_with('[') {
            inside = line.to_ascii_lowercase().starts_with(&section);
        } else if inside && line.to_ascii_lowercase().starts_with(&name) {
            let mut data = line[name.len()..].to_string();
            // long binary data goes on in the next lines
            while data.starts_with("hex") && data.ends_with('\\') {
                data.pop();
                data.push_str(lines.next().unwrap_or_default().trim_start());
            }
            let known = data.starts_with("dword:")
                || data.starts_with("hex")
                || (data.starts_with('"') && !data.contains("\\x"));
            return known
                .then_some(Some(data))
                .ok_or("it has another type".into());
        }
    }
    Ok(None)
}

/// The .reg file that makes these changes; None deletes a value.
fn registry_file(changes: &[(String, String, Option<String>)]) -> String {
    let mut text = "Windows Registry Editor Version 5.00\r\n".to_string();
    for (key, name, data) in changes {
        let key =
            key.replacen("HKCU", "HKEY_CURRENT_USER", 1)
                .replacen("HKLM", "HKEY_LOCAL_MACHINE", 1);
        let data = data.as_deref().unwrap_or("-");
        text.push_str(&format!("\r\n[{key}]\r\n{}={data}\r\n", quoted(name)));
    }
    text
}

/// What to write so that the prefix has the wanted values and nothing of
/// fixes that are off, and what to remember of it.
type Plan = (Vec<(String, String, Option<String>)>, Vec<Written>);

fn plan_registry(
    prefix: &Path,
    record: &[Written],
    wanted: &[RegistryValue],
) -> Result<Plan, String> {
    let now = |key: &str, name: &str| {
        registry_value(prefix, key, name).map_err(|e| format!("{key} {name}: {e}"))
    };
    let mut changes = Vec::new();
    for old in record {
        // a value that somebody changed since is theirs
        if !wanted.iter().any(|v| old.is(&v.key, &v.name))
            && now(&old.key, &old.name)?.as_ref() == Some(&old.data)
        {
            changes.push((old.key.clone(), old.name.clone(), old.before.clone()));
        }
    }
    let mut written = Vec::new();
    for value in wanted {
        let found = now(&value.key, &value.name)?;
        if found.as_ref() != Some(&value.data) {
            changes.push((
                value.key.clone(),
                value.name.clone(),
                Some(value.data.clone()),
            ));
        }
        let before = match record.iter().find(|old| old.is(&value.key, &value.name)) {
            Some(old) => old.before.clone(),
            None => found,
        };
        written.push(Written {
            key: value.key.clone(),
            name: value.name.clone(),
            data: value.data.clone(),
            before,
        });
    }
    Ok((changes, written))
}

/// With the prefix locked: the registry values of the game's fixes, and those
/// of fixes that are off now as they were before. Programs read them when they
/// start, but it waits while one runs, as Retina mode does. The game starts
/// either way.
pub(super) fn set_registry(wine: &Wine, wanted: &[RegistryValue]) {
    let prefix = &wine.prefix;
    let mut record = read_record(prefix).unwrap_or_default();
    if wanted.is_empty() && record.registry.is_empty() {
        return;
    }
    let mut set = || -> Result<bool, String> {
        let (changes, written) = plan_registry(prefix, &record.registry, wanted)?;
        if changes.is_empty() && written == record.registry {
            return Ok(false);
        }
        let list = crate::processes::list();
        if processes::in_prefix(&list, prefix)
            .iter()
            .any(|p| !p.system)
        {
            return Err("the prefix is in use".into());
        }
        // the files are complete once the server has ended
        super::stop_server(prefix);
        let (changes, written) = plan_registry(prefix, &record.registry, wanted)?;
        // First the record, with what to take back: it has to survive a crash.
        // Values of fixes that are off stay in it until they are gone.
        let mut both = written.clone();
        both.extend(
            (record.registry.iter())
                .filter(|old| !written.iter().any(|new| new.is(&old.key, &old.name)))
                .cloned(),
        );
        record.registry = both;
        write_record(prefix, &record).map_err(|e| e.to_string())?;
        let file = prefix.join("drive_c/hydra-fixes.reg");
        std::fs::write(&file, registry_file(&changes)).map_err(|e| e.to_string())?;
        let result = wine.run_to_end(&["regedit", "/S", r"C:\hydra-fixes.reg"], BOOT_TIMEOUT);
        let _ = std::fs::remove_file(&file);
        super::stop_server(prefix);
        result?;
        // regedit doesn't tell whether it wrote everything
        let (left, _) = plan_registry(prefix, &record.registry, wanted)?;
        if !left.is_empty() {
            return Err(format!("{} values weren't written", left.len()));
        }
        record.registry = written;
        write_record(prefix, &record).map_err(|e| e.to_string())?;
        Ok(true)
    };
    match set() {
        Ok(true) => log::info!("[mac_wine] set the fixes of {}", prefix.display()),
        Ok(false) => {}
        Err(error) => log::warn!("[mac_wine] fixes of {}: {error}", prefix.display()),
    }
}

/// The client that `steam` links into a prefix stays shared.
fn is_shared_steam(link: &Path) -> bool {
    link.ends_with("AppData/Local/Steam")
        && link
            .read_link()
            .is_ok_and(|target| target.ends_with("AppData/Local/Steam"))
}

/// Wine links Documents, Desktop, Downloads and more to the user's own
/// folders. A game's saves and shortcuts belong in its prefix (cloud saves
/// read them there), and macOS would ask for access to each of those folders.
fn keep_user_folders_inside(prefix: &Path) -> std::io::Result<()> {
    let prefix = prefix.canonicalize()?;
    let mut folders = vec![(prefix.join("drive_c/users"), 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in std::fs::read_dir(&folder)?.flatten() {
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_symlink() {
                let inside = path
                    .canonicalize()
                    .is_ok_and(|target| target.starts_with(&prefix));
                if !inside && !is_shared_steam(&path) {
                    std::fs::remove_file(&path)?;
                    std::fs::create_dir(&path)?;
                }
            } else if kind.is_dir() && depth < 4 {
                folders.push((path, depth + 1));
            }
        }
    }
    Ok(())
}

/// The Windows folders and the runtime folder their DLLs come from.
const SYSTEM_FOLDERS: [(&str, &str); 2] = [
    ("system32", "aarch64-windows"),
    ("syswow64", "i386-windows"),
];

/// Where Wine puts its own files. Games are elsewhere, and keep their modes.
const WINES_FOLDERS: [&str; 9] = [
    "windows",
    "Program Files/Common Files",
    "Program Files/Internet Explorer",
    "Program Files/Windows Media Player",
    "Program Files/Windows NT",
    "Program Files (x86)/Common Files",
    "Program Files (x86)/Internet Explorer",
    "Program Files (x86)/Windows Media Player",
    "Program Files (x86)/Windows NT",
];

/// A runtime that is kept read-only gives its mode to the files of a prefix.
/// Wine then leaves them as they are for any later runtime, and says nothing.
fn make_writable(prefix: &Path) -> std::io::Result<()> {
    let mut folders: Vec<PathBuf> = (WINES_FOLDERS.iter())
        .map(|name| prefix.join("drive_c").join(name))
        .filter(|folder| folder.symlink_metadata().is_ok_and(|m| m.is_dir()))
        .collect();
    while let Some(folder) = folders.pop() {
        writable(&folder)?;
        for entry in std::fs::read_dir(&folder)?.flatten() {
            let kind = entry.file_type()?;
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                writable(&entry.path())?;
            }
        }
    }
    Ok(())
}

fn writable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path)?.permissions().mode();
    if mode & 0o200 == 0 {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o200))?;
    }
    Ok(())
}

/// Wine copies its DLLs (over 700 MB) into every prefix. On APFS the copies
/// become clones of the runtime's files, which take no space.
fn share_with_runtime(prefix: &Path, root: &Path) {
    let mut shared = 0_u64;
    for (folder, architecture) in SYSTEM_FOLDERS {
        let source = root.join("lib/wine").join(architecture);
        let folder = prefix.join("drive_c/windows").join(folder);
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (copy, original) = (entry.path(), source.join(entry.file_name()));
            if entry.file_type().is_ok_and(|kind| kind.is_file())
                && same_content(&copy, &original).unwrap_or(false)
                && clone_only(&original, &copy).is_ok()
            {
                shared += entry.metadata().map_or(0, |m| m.len());
            }
        }
    }
    log::info!(
        "[mac_wine] {} shares {} MB with the runtime",
        prefix.display(),
        shared >> 20
    );
}

fn same_content(a: &Path, b: &Path) -> std::io::Result<bool> {
    if std::fs::metadata(a)?.len() != std::fs::metadata(b)?.len() {
        return Ok(false);
    }
    Ok(std::fs::read(a)? == std::fs::read(b)?)
}

fn partial_name(target: &Path) -> PathBuf {
    target.with_file_name(format!(".{}", uuid::Uuid::new_v4()))
}

fn clone_only(source: &Path, target: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let partial = partial_name(target);
    let c_path = |path: &Path| std::ffi::CString::new(path.as_os_str().as_bytes());
    let (from, to) = (c_path(source)?, c_path(&partial)?);
    // SAFETY: clonefile(2) with two valid C strings.
    if unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let moved = writable(&partial).and_then(|()| std::fs::rename(&partial, target));
    moved.inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })
}

#[cfg(test)]
mod tests {
    use super::super::runtime::tests::Folder;
    use super::*;

    #[test]
    fn uses_only_new_folders_and_its_own() {
        let folder = Folder::new();
        let prefix = folder.0.join("prefix");
        assert!(is_ours(&prefix), "does not exist yet");
        std::fs::create_dir(&prefix).unwrap();
        assert!(is_ours(&prefix), "empty");
        std::fs::write(prefix.join("cxbottle.conf"), "").unwrap();
        assert!(!is_ours(&prefix), "somebody's bottle");
        write_record(&prefix, &Record::default()).unwrap();
        assert!(is_ours(&prefix));
    }

    #[test]
    fn registry_values_are_found_in_wines_files() {
        let folder = Folder::new();
        let file = "WINE REGISTRY Version 2\n\n[Software\\\\Wine] 1798258734\n#time=1\n\
            \"Version\"=\"win10\"\n\n[Software\\\\Wine\\\\X11 Driver] 1\n\
            \"Long\"=hex:01,02,\\\n  03\n\"Number\"=dword:0000000a\n\"Path\"=str(2):\"%a%\"\n";
        std::fs::write(folder.0.join("user.reg"), file).unwrap();
        let value = |key: &str, name: &str| registry_value(&folder.0, key, name);
        let found = |data: &str| Ok(Some(data.to_string()));
        let driver = r"HKCU\Software\Wine\X11 Driver";
        assert_eq!(value(r"HKCU\software\wine", "version"), found("\"win10\""));
        assert_eq!(value(driver, "Version"), Ok(None), "another key's");
        assert_eq!(value(driver, "Number"), found("dword:0000000a"));
        assert_eq!(value(driver, "Long"), found("hex:01,02,03"));
        assert!(value(driver, "Path").is_err());
        assert!(value(r"HKLM\Software\Wine", "Version").is_err(), "no file");
    }

    #[test]
    fn registry_values_go_back_when_a_fix_is_off() {
        let folder = Folder::new();
        let key = r"HKCU\Software\Wine";
        let has = |data: &str| {
            let text = format!("[Software\\\\Wine] 1\n\"Version\"={data}\n");
            std::fs::write(folder.0.join("user.reg"), text).unwrap();
        };
        let wanted = [RegistryValue {
            key: key.into(),
            name: "Version".into(),
            data: "\"win7\"".into(),
        }];
        let change = |data: &str| {
            (
                key.to_string(),
                "Version".to_string(),
                Some(data.to_string()),
            )
        };
        has("\"win10\"");
        let (changes, record) = plan_registry(&folder.0, &[], &wanted).unwrap();
        assert_eq!(changes, [change("\"win7\"")]);
        assert_eq!(record[0].before.as_deref(), Some("\"win10\""));
        has("\"win7\"");
        // on again: nothing to do, and the old value isn't forgotten
        let again = plan_registry(&folder.0, &record, &wanted).unwrap();
        assert_eq!(again, (vec![], record.clone()));
        // off
        let (changes, left) = plan_registry(&folder.0, &record, &[]).unwrap();
        assert_eq!((changes, left), (vec![change("\"win10\"")], vec![]));
        // off, but the user chose another one meanwhile
        has("\"win81\"");
        let (changes, _) = plan_registry(&folder.0, &record, &[]).unwrap();
        assert_eq!(changes, []);
    }

    #[test]
    fn a_reg_file_sets_and_deletes() {
        let change = |name: &str, data: Option<&str>| {
            (
                r"HKCU\Software\A".into(),
                name.into(),
                data.map(str::to_string),
            )
        };
        assert_eq!(
            registry_file(&[change("a", Some("\"b\"")), change("c", None)]),
            "Windows Registry Editor Version 5.00\r\n\
             \r\n[HKEY_CURRENT_USER\\Software\\A]\r\n\"a\"=\"b\"\r\n\
             \r\n[HKEY_CURRENT_USER\\Software\\A]\r\n\"c\"=-\r\n"
        );
    }

    #[test]
    fn wines_files_can_be_replaced_and_a_games_stay_as_they_are() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new();
        make_writable(&folder.0).unwrap();
        let file = |name: &str| {
            let path = folder.0.join("drive_c").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "x").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
            path
        };
        let wines = [
            file("windows/system32/drivers/a.sys"),
            file("Program Files/Internet Explorer/iexplore.exe"),
        ];
        let game = file("Program Files/Game/game.exe");
        let outside = file("../outside.dll");
        std::os::unix::fs::symlink(&outside, folder.0.join("drive_c/windows/link.dll")).unwrap();
        make_writable(&folder.0).unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(wines.each_ref().map(|path| mode(path)), [0o644, 0o644]);
        assert_eq!([mode(&game), mode(&outside)], [0o444, 0o444]);

        let copy = folder.0.join("copy.dll");
        clone_only(&outside, &copy).unwrap();
        assert_eq!(mode(&copy), 0o644);
    }

    #[test]
    fn user_folders_stay_in_the_prefix() {
        let folder = Folder::new();
        let (prefix, home) = (folder.0.join("prefix"), folder.0.join("home"));
        let user = prefix.join("drive_c/users/me");
        std::fs::create_dir_all(user.join("AppData/Roaming")).unwrap();
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        std::fs::write(home.join("Documents/thesis.txt"), "mine").unwrap();
        let link = |target: &Path, name: &str| {
            std::os::unix::fs::symlink(target, user.join(name)).unwrap();
        };
        link(&home.join("Documents"), "Documents");
        link(&home.join("gone"), "Desktop");
        link(Path::new("AppData/Roaming"), "Application Data");
        keep_user_folders_inside(&prefix).unwrap();
        for name in ["Documents", "Desktop"] {
            let kind = std::fs::symlink_metadata(user.join(name)).unwrap();
            assert!(kind.is_dir(), "{name}");
        }
        let kept = std::fs::symlink_metadata(user.join("Application Data")).unwrap();
        assert!(kept.is_symlink());
        // the user's own folder is as it was
        let thesis = std::fs::read_to_string(home.join("Documents/thesis.txt")).unwrap();
        assert_eq!(thesis, "mine");
    }
}

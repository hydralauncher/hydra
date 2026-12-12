//! Emulator detection: finding an emulator's executable (also in the
//! download folders, among the emulators Hydra installed and in macOS app
//! bundles), checking it and reading its version; plus RetroArch's
//! detection.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use crate::known::KnownBinary;
use crate::paths;

#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    pub executable_path: String,
    pub detected_version: Option<String>,
}

fn s(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn current_platform() -> &'static str {
    if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

// ---- macOS app bundles

pub fn find_mac_app_bundle_root(target: &str) -> Option<String> {
    if !cfg!(target_os = "macos") || target.is_empty() {
        return None;
    }
    let path = Path::new(target);
    let mut root = PathBuf::new();
    for part in path.components() {
        root.push(part);
        if part
            .as_os_str()
            .to_string_lossy()
            .to_lowercase()
            .ends_with(".app")
        {
            return root.is_dir().then(|| s(&root));
        }
    }
    None
}

#[cfg(unix)]
fn can_execute(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn can_execute(path: &Path) -> bool {
    path.is_file()
}

pub fn resolve_mac_app_bundle_executable(target: &str) -> Option<String> {
    let root = find_mac_app_bundle_root(target)?;
    let macos = Path::new(&root).join("Contents").join("MacOS");
    let plist = Path::new(&root).join("Contents").join("Info.plist");
    if plist.exists()
        && let Ok(out) = hydra_core::process::command("plutil")
            .args(["-extract", "CFBundleExecutable", "raw"])
            .arg(&plist)
            .output()
        && out.status.success()
    {
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !name.is_empty() {
            let candidate = macos.join(name);
            return can_execute(&candidate).then(|| s(&candidate));
        }
    }
    fs::read_dir(&macos)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| can_execute(p))
        .map(|p| s(&p))
}

/// The binary inside a .app, else the path.
pub fn resolve_executable_target(executable_path: &str) -> Option<String> {
    if executable_path.is_empty() {
        return None;
    }
    if find_mac_app_bundle_root(executable_path).is_some() {
        return resolve_mac_app_bundle_executable(executable_path);
    }
    Some(executable_path.to_string())
}

// ---- executable checks

const NON_EXECUTABLE_EXTENSIONS: [&str; 42] = [
    ".jpg", ".jpeg", ".png", ".gif", ".bmp", ".webp", ".svg", ".ico", ".mp3", ".wav", ".flac",
    ".ogg", ".mp4", ".mkv", ".avi", ".mov", ".webm", ".txt", ".md", ".pdf", ".doc", ".docx",
    ".rtf", ".zip", ".rar", ".7z", ".tar", ".gz", ".xz", ".iso", ".bin", ".cue", ".chd", ".pkg",
    ".cso", ".json", ".xml", ".ini", ".cfg", ".log", ".html", ".htm",
];

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default()
}

/// "MZ" then "PE\0\0" at e_lfanew.
pub fn has_pe_header(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut dos = [0u8; 64];
    if file.read_exact(&mut dos).is_err() || &dos[..2] != b"MZ" {
        return false;
    }
    let offset = u32::from_le_bytes([dos[0x3c], dos[0x3d], dos[0x3e], dos[0x3f]]) as u64;
    use std::io::{Seek, SeekFrom};
    let mut sig = [0u8; 4];
    file.seek(SeekFrom::Start(offset)).is_ok()
        && file.read_exact(&mut sig).is_ok()
        && sig == *b"PE\0\0"
}

#[cfg(unix)]
fn has_executable_file_header(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut prefix = [0u8; 4];
    let read = file.read(&mut prefix).unwrap_or(0);
    if read >= 2 && &prefix[..2] == b"#!" {
        return true;
    }
    if read < 4 {
        return false;
    }
    if prefix == [0x7f, b'E', b'L', b'F'] {
        return true;
    }
    let hex: String = prefix.iter().map(|b| format!("{b:02x}")).collect();
    if [
        "feedface", "cefaedfe", "feedfacf", "cffaedfe", "cafebabe", "bebafeca", "cafebabf",
        "bfbafeca",
    ]
    .contains(&hex.as_str())
    {
        return true;
    }
    &prefix[..2] == b"MZ" && has_pe_header(path)
}

pub fn is_valid_executable(executable_path: &str) -> bool {
    if executable_path.is_empty() {
        return false;
    }
    let path = Path::new(executable_path);
    if !path.exists() {
        return false;
    }
    let ext = extension(path);
    if find_mac_app_bundle_root(executable_path).is_some() {
        if ext != ".app" {
            return false;
        }
        #[cfg(unix)]
        return resolve_mac_app_bundle_executable(executable_path)
            .is_some_and(|exe| has_executable_file_header(Path::new(&exe)));
    }
    if !path.is_file() {
        return false;
    }
    if NON_EXECUTABLE_EXTENSIONS.contains(&ext.as_str()) {
        return false;
    }
    #[cfg(windows)]
    {
        if ext == ".exe" {
            return has_pe_header(path);
        }
        ext == ".bat" || ext == ".cmd"
    }
    #[cfg(unix)]
    {
        can_execute(path) && has_executable_file_header(path)
    }
}

/// PPSSPP and Dolphin by name, shadPS4 only as its Qt launcher (the SDL
/// core alone isn't what Hydra launches).
pub fn is_executable_name_expected(executable_path: &str, binary: &str) -> bool {
    if binary != "ppsspp" && binary != "dolphin" && binary != "shadps4" {
        return true;
    }
    let name = executable_path
        .rsplit(if cfg!(windows) {
            &['\\', '/'][..]
        } else {
            &['/'][..]
        })
        .next()
        .unwrap_or(executable_path)
        .to_lowercase();
    if binary == "shadps4" {
        return name.contains("qtlauncher");
    }
    if !name.contains(binary) {
        return false;
    }
    !(cfg!(target_os = "linux") && binary == "dolphin" && name == "dolphin")
}

pub fn is_valid_for_binary(executable_path: &str, binary: &str) -> bool {
    is_valid_executable(executable_path) && is_executable_name_expected(executable_path, binary)
}

// ---- the version probe

/// The first version in the output: digits, a dot, digits, then any run of
/// `[a-zA-Z0-9.-]`.
pub fn find_version(output: &str) -> Option<String> {
    let bytes = output.as_bytes();
    let digits = |from: usize| {
        let mut i = from;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let major_end = digits(i);
        if major_end < bytes.len() && bytes[major_end] == b'.' {
            let minor_end = digits(major_end + 1);
            if minor_end > major_end + 1 {
                // a third number is part of the trailing [a-zA-Z0-9.-] run
                let mut end = minor_end;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric()
                        || bytes[end] == b'.'
                        || bytes[end] == b'-')
                {
                    end += 1;
                }
                return Some(output[i..end].to_string());
            }
        }
        i = major_end;
    }
    None
}

fn run_with_timeout(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    // test runs start no external process (hydra_core::test_mode): the
    // version probe runs whatever file a picker or a script handed it.
    // The one stand-in a test run may launch (HYDRA_DEV_STAND_IN_EMULATOR)
    // answers it too, so its version shows as a real emulator's would.
    let stand_in = std::env::var_os("HYDRA_DEV_STAND_IN_EMULATOR").is_some_and(|path| {
        !path.is_empty() && std::path::Path::new(&path) == std::path::Path::new(program)
    });
    if !stand_in && hydra_core::test_mode::block("emulator version probe") {
        return None;
    }
    // (hydra_core::process::command refuses every process in a test run,
    // as spawn_detached's stand-in path also goes around it)
    let mut command = if stand_in {
        std::process::Command::new(program)
    } else {
        hydra_core::process::command(program)
    };
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().ok()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    std::thread::spawn(move || {
        let mut out = String::new();
        if let Some(s) = stdout.as_mut() {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            out.push_str(&String::from_utf8_lossy(&buf));
        }
        out.push('\n');
        if let Some(s) = stderr.as_mut() {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            out.push_str(&String::from_utf8_lossy(&buf));
        }
        let _ = tx.send(out);
    });
    match rx.recv_timeout(timeout) {
        Ok(out) => {
            let _ = child.wait();
            Some(out)
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    }
}

/// Runs the binary with its version flags (5s each); shadPS4 has none, so
/// its install's record is read.
pub fn emulator_version(executable_path: &str, binary: &KnownBinary) -> Option<String> {
    if binary.binary == "shadps4" {
        return crate::shadps4::installed_version(executable_path);
    }
    if binary.version_flags.is_empty()
        || binary.version_probe_disabled.contains(&current_platform())
    {
        return None;
    }
    let target = resolve_executable_target(executable_path)?;
    binary.version_flags.iter().find_map(|flag| {
        run_with_timeout(&target, &[flag], Duration::from_secs(5)).and_then(|o| find_version(&o))
    })
}

// ---- detection

fn lookup_on_path(name: &str) -> Option<String> {
    if paths::test_home().is_some() {
        return None;
    }
    let out = run_with_timeout(
        if cfg!(windows) { "where" } else { "which" },
        &[name],
        Duration::from_secs(3),
    )?;
    let first = out
        .lines()
        .find(|l| !l.trim().is_empty())?
        .trim()
        .to_string();
    Path::new(&first).exists().then_some(first)
}

fn exists(path: &Path) -> bool {
    path.exists()
}

fn linux_search_dirs() -> Vec<PathBuf> {
    let home = paths::home();
    let mut dirs = Vec::new();
    if paths::test_home().is_none() {
        dirs.extend(
            ["/usr/bin", "/usr/local/bin", "/var/lib/flatpak/exports/bin"].map(PathBuf::from),
        );
    }
    dirs.extend([
        home.join(".local").join("bin"),
        home.join(".local")
            .join("share")
            .join("flatpak")
            .join("exports")
            .join("bin"),
        home.join("Applications"),
    ]);
    if paths::test_home().is_none() {
        dirs.push(PathBuf::from("/opt"));
    }
    dirs
}

fn linux_appimage_dirs() -> Vec<PathBuf> {
    let home = paths::home();
    let mut dirs = vec![
        home.clone(),
        home.join("Downloads"),
        home.join("Desktop"),
        home.join("Applications"),
        home.join("AppImages"),
        home.join(".local").join("bin"),
    ];
    if paths::test_home().is_none() {
        dirs.push(PathBuf::from("/opt"));
    }
    dirs
}

fn windows_search_dirs() -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = match paths::test_home() {
        Some(home) => vec![
            home.join("Program Files"),
            home.join("Program Files (x86)"),
            paths::local_app_data(),
        ],
        None => vec![
            std::env::var_os("ProgramFiles")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Program Files")),
            std::env::var_os("ProgramFiles(x86)")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)")),
            paths::local_app_data(),
        ],
    };
    roots
        .into_iter()
        .flat_map(|root| [root.clone(), root.join("Programs")])
        .collect()
}

fn windows_portable_dirs() -> Vec<PathBuf> {
    let home = paths::home();
    let mut dirs = vec![
        home.join("Downloads"),
        home.join("Desktop"),
        home.join("Emulators"),
    ];
    if paths::test_home().is_none() {
        dirs.push(PathBuf::from(r"D:\Emulators"));
        dirs.push(PathBuf::from(r"C:\Emulators"));
    }
    dirs.push(
        home.join("emudeck")
            .join("EmulationStation-DE")
            .join("Emulators"),
    );
    dirs
}

fn windows_drive_roots() -> Vec<PathBuf> {
    if paths::test_home().is_some() {
        return Vec::new();
    }
    let system = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .to_uppercase();
    let mut drives = vec![system.clone()];
    drives.extend(
        "CDEFGHIJKLMNOPQRSTUVWXYZ"
            .chars()
            .map(|c| format!("{c}:"))
            .filter(|d| *d != system),
    );
    drives
        .into_iter()
        .map(|d| PathBuf::from(format!("{d}\\")))
        .collect()
}

/// "duckstation-qt.exe" -> "duckstation"
fn binary_subdir_name(name: &str) -> String {
    let base = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name);
    base.split(['-', '_']).next().unwrap_or(base).to_string()
}

fn search_in_dirs(names: &[&str], dirs: &[PathBuf]) -> Option<String> {
    for dir in dirs {
        if !exists(dir) {
            continue;
        }
        for name in names {
            let direct = dir.join(name);
            if exists(&direct) {
                return Some(s(&direct));
            }
            let sub = dir.join(binary_subdir_name(name)).join(name);
            if exists(&sub) {
                return Some(s(&sub));
            }
        }
    }
    None
}

fn read_dir_names(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn search_portable_windows(names: &[&str], dirs: &[PathBuf]) -> Option<String> {
    for dir in dirs {
        for entry in read_dir_names(dir) {
            let sub = dir.join(&entry);
            if !sub.is_dir() {
                continue;
            }
            for name in names {
                let candidate = sub.join(name);
                if exists(&candidate) {
                    return Some(s(&candidate));
                }
            }
        }
    }
    None
}

fn find_appimage(binary: &str, keywords: &[&str], dirs: &[PathBuf]) -> Option<String> {
    for dir in dirs {
        for entry in read_dir_names(dir) {
            let lower = entry.to_lowercase();
            if !lower.ends_with(".appimage") {
                continue;
            }
            if !keywords.iter().any(|k| lower.contains(&k.to_lowercase())) {
                continue;
            }
            let full = dir.join(&entry);
            if !is_executable_name_expected(&s(&full), binary) {
                continue;
            }
            if exists(&full) {
                return Some(s(&full));
            }
        }
    }
    None
}

fn try_flatpak(ids: &[&str]) -> Option<String> {
    if !cfg!(target_os = "linux") || paths::test_home().is_some() {
        return None;
    }
    for id in ids {
        let ok = hydra_core::process::command("flatpak")
            .args(["info", id])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            continue;
        }
        let user = paths::home()
            .join(".local")
            .join("share")
            .join("flatpak")
            .join("exports")
            .join("bin")
            .join(id);
        if exists(&user) {
            return Some(s(&user));
        }
        let system = Path::new("/var/lib/flatpak/exports/bin").join(id);
        if exists(&system) {
            return Some(s(&system));
        }
    }
    None
}

fn executable_names(binary: &KnownBinary) -> &'static [&'static str] {
    if cfg!(windows) {
        binary.windows_names
    } else {
        binary.linux_names
    }
}

// ---- the emulators Hydra installed

/// Depth-first, the first known file name (any platform's) or .app bundle.
pub fn find_managed_executable(root: &Path, binary: &KnownBinary) -> Option<String> {
    let names: Vec<String> = binary
        .linux_names
        .iter()
        .chain(binary.windows_names)
        .map(|n| n.to_lowercase())
        .collect();
    let bundles: Vec<String> = binary
        .macos_bundle_names
        .iter()
        .map(|n| n.to_lowercase())
        .collect();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if bundles.contains(&name) {
                    return Some(s(&path));
                }
                stack.push(path);
            } else if kind.is_file() && names.contains(&name) {
                return Some(s(&path));
            }
        }
    }
    None
}

// ---- the download folders

const MAX_SEARCH_DEPTH: usize = 4;
const MAX_SEARCHED_DIRECTORIES: usize = 2_000;

fn find_direct(dir: &Path, names: &[&str], binary: &KnownBinary) -> Option<String> {
    names
        .iter()
        .map(|n| s(&dir.join(n)))
        .find(|candidate| is_valid_for_binary(candidate, binary.binary))
}

fn find_valid_appimage(dir: &Path, binary: &KnownBinary) -> Option<String> {
    let keywords = [
        binary.binary.to_lowercase(),
        binary.display_name.to_lowercase(),
    ];
    read_dir_names(dir)
        .into_iter()
        .find(|entry| {
            let lower = entry.to_lowercase();
            lower.ends_with(".appimage")
                && keywords.iter().any(|k| lower.contains(k.as_str()))
                && is_valid_for_binary(&s(&dir.join(entry)), binary.binary)
        })
        .map(|entry| s(&dir.join(entry)))
}

fn find_in_nested(dir: &Path, names: &[&str], binary: &KnownBinary) -> Option<String> {
    let mut pending = vec![(dir.to_path_buf(), 0usize)];
    let mut index = 0;
    while index < pending.len() && index < MAX_SEARCHED_DIRECTORIES {
        let (current, depth) = pending[index].clone();
        index += 1;
        if let Some(found) = find_direct(&current, names, binary) {
            return Some(found);
        }
        if cfg!(target_os = "linux")
            && let Some(found) = find_valid_appimage(&current, binary)
        {
            return Some(found);
        }
        if depth >= MAX_SEARCH_DEPTH {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&current) {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    pending.push((entry.path(), depth + 1));
                }
            }
        }
    }
    None
}

pub fn find_in_download_directories(
    binary: &KnownBinary,
    directories: &[PathBuf],
) -> Option<String> {
    let mut names: Vec<&str> = executable_names(binary).to_vec();
    names.extend(binary.macos_bundle_names);
    for directory in directories {
        if let Some(found) = find_direct(directory, &names, binary) {
            return Some(found);
        }
        let named = [
            directory.join(binary.display_name),
            directory.join(binary.binary),
        ];
        for (i, emulator_dir) in named.iter().enumerate() {
            if i == 1 && named[0] == named[1] {
                continue;
            }
            if let Some(managed) = find_managed_executable(emulator_dir, binary)
                && is_valid_for_binary(&managed, binary.binary)
            {
                return Some(managed);
            }
            if let Some(found) = find_in_nested(emulator_dir, &names, binary) {
                return Some(found);
            }
        }
        if let Some(found) = find_in_nested(directory, &names, binary) {
            return Some(found);
        }
    }
    None
}

fn find_platform_install(
    binary: &KnownBinary,
    names: &[&str],
    download_directories: &[PathBuf],
    include_drive_roots: bool,
) -> Option<String> {
    let dirs = if cfg!(windows) {
        windows_search_dirs()
    } else if cfg!(target_os = "macos") {
        Vec::new()
    } else {
        linux_search_dirs()
    };
    if let Some(found) = search_in_dirs(names, &dirs) {
        return Some(found);
    }
    if let Some(found) = find_in_download_directories(binary, download_directories) {
        return Some(found);
    }
    if cfg!(windows) {
        let portable = search_portable_windows(names, &windows_portable_dirs());
        if portable.is_some() || !include_drive_roots {
            return portable;
        }
        return search_portable_windows(names, &windows_drive_roots());
    }
    if cfg!(target_os = "macos") {
        return None;
    }
    find_appimage(
        binary.binary,
        &[binary.binary, binary.display_name],
        &linux_appimage_dirs(),
    )
}

fn find_mac_app(binary: &KnownBinary) -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let mut dirs = vec![paths::home().join("Applications")];
    if paths::test_home().is_none() {
        dirs.insert(0, PathBuf::from("/Applications"));
    }
    search_in_dirs(binary.macos_bundle_names, &dirs)
}

/// Options for `detect`.
#[derive(Clone, Debug, Default)]
pub struct DetectOptions {
    pub resolve_version: bool,
    pub include_drive_roots: bool,
    pub download_directories: Vec<PathBuf>,
}

pub fn detect(binary: &KnownBinary, options: &DetectOptions) -> Option<Detection> {
    let names = executable_names(binary);
    let version = |path: &str| {
        options
            .resolve_version
            .then(|| emulator_version(path, binary))
            .flatten()
    };
    let found = find_mac_app(binary)
        .or_else(|| names.iter().find_map(|n| lookup_on_path(n)))
        .or_else(|| {
            find_platform_install(
                binary,
                names,
                &options.download_directories,
                options.include_drive_roots,
            )
        });
    if let Some(path) = found {
        return Some(Detection {
            detected_version: version(&path),
            executable_path: path,
        });
    }
    try_flatpak(binary.flatpak_ids).map(|path| Detection {
        executable_path: path,
        detected_version: None,
    })
}

/// Detection that also searches the configured downloads folder and the
/// system Downloads folder.
pub fn download_directories(configured_downloads: Option<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let system_downloads = paths::home().join("Downloads");
    for dir in configured_downloads.into_iter().chain([system_downloads]) {
        if !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

// ---- RetroArch

pub fn is_likely_retroarch(executable_path: &str) -> bool {
    Path::new(executable_path)
        .file_name()
        .is_some_and(|n| n.to_string_lossy().to_lowercase().contains("retroarch"))
}

fn find_retroarch_in_managed_dir(root: &Path) -> Option<String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(path);
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let matches = if cfg!(windows) {
                name == "retroarch.exe"
            } else {
                name == "retroarch" || name.ends_with(".appimage")
            };
            if matches {
                return Some(s(&path));
            }
        }
    }
    None
}

/// The generic search, then Downloads/RetroArch and
/// <userData>/retroarch/emulator (where Hydra installs it).
pub fn detect_retroarch(
    options: &DetectOptions,
    downloads_root: Option<&Path>,
    user_data: &Path,
) -> Option<Detection> {
    let generic = detect(
        &crate::known::RETROARCH,
        &DetectOptions {
            download_directories: Vec::new(),
            ..options.clone()
        },
    );
    if generic.is_some() {
        return generic;
    }
    let candidates = downloads_root
        .map(|d| d.join("RetroArch"))
        .into_iter()
        .chain([user_data.join("retroarch").join("emulator")]);
    for dir in candidates {
        if let Some(path) = find_retroarch_in_managed_dir(&dir) {
            return Some(Detection {
                detected_version: options
                    .resolve_version
                    .then(|| emulator_version(&path, &crate::known::RETROARCH))
                    .flatten(),
                executable_path: path,
            });
        }
    }
    None
}

fn strip_quotes(value: &str) -> &str {
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

fn resolve_libretro_path(raw: &str, cfg_path: &Path) -> PathBuf {
    let dir = cfg_path.parent().unwrap_or(Path::new(""));
    if let Some(rel) = raw.strip_prefix(':') {
        return dir.join(rel.trim_start_matches(['\\', '/']));
    }
    if let Some(rel) = raw.strip_prefix('~') {
        return paths::home().join(rel.trim_start_matches(['\\', '/']));
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        dir.join(raw)
    }
}

fn read_libretro_directory(cfg_path: &Path) -> Option<PathBuf> {
    let content = fs::read_to_string(cfg_path).ok()?;
    for line in content.split('\n') {
        let Some(eq) = line.find('=') else { continue };
        if line[..eq].trim() != "libretro_directory" {
            continue;
        }
        let raw = strip_quotes(line[eq + 1..].trim());
        if raw.is_empty() {
            return None;
        }
        return Some(resolve_libretro_path(raw, cfg_path));
    }
    None
}

/// retroarch.cfg's libretro_directory, else a `cores` folder in a config
/// root.
pub fn detect_retroarch_cores_dir(executable_path: &str) -> Option<String> {
    for cfg in paths::retroarch_config_candidates(executable_path) {
        if let Some(dir) = read_libretro_directory(&cfg)
            && dir.is_dir()
        {
            return Some(s(&dir));
        }
    }
    paths::retroarch_config_roots(executable_path)
        .into_iter()
        .map(|root| root.join("cores"))
        .find(|dir| dir.is_dir())
        .map(|dir| s(&dir))
}

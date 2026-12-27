//! Installed Steam games on this machine: the Steam folder and its library
//! folders, the app manifests and install folders (and whether an executable
//! belongs to a Steam install), and the launch executables from
//! `appcache/appinfo.vdf`. The one Steam library reader: everything that
//! looks at Steam's libraries goes through here.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

/// The Steam folder. `HYDRA_STEAM_PATH` points it at a fixture copy for
/// tests (nothing then reads or writes the real Steam install).
pub fn steam_location() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HYDRA_STEAM_PATH").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(path));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let output = crate::process::system(crate::process::system32("reg.exe"))
            .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        // The registry's forward slashes become backslashes.
        parse_reg_value(&text, "SteamPath").map(|p| PathBuf::from(p.replace('/', "\\")))
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library/Application Support/Steam"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let candidates = [
            home.join(".steam/steam"),
            home.join(".local/share/Steam"),
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
            home.join("snap/steam/common/.local/share/Steam"),
        ];
        candidates
            .iter()
            .find(|p| p.exists())
            .cloned()
            .or_else(|| candidates.first().cloned())
    }
}

/// The value of `name` in `reg query` output (`    SteamPath    REG_SZ    c:/program files (x86)/steam`).
pub fn parse_reg_value(output: &str, name: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix(name)?;
        let rest = rest.trim_start();
        let rest = rest
            .strip_prefix("REG_SZ")
            .or_else(|| rest.strip_prefix("REG_EXPAND_SZ"))?;
        let value = rest.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

/// Every `"path"` value and numbered entry of `libraryfolders.vdf` that is
/// an absolute path.
pub fn parse_library_folder_paths(content: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut paths = Vec::new();
    let mut numbered = Vec::new();
    let tokens = quoted_tokens(content);
    for pair in tokens.windows(2) {
        let (key, value) = (&pair[0], &pair[1]);
        if key == "path" {
            paths.push(value.replace("\\\\", "\\"));
        } else if !key.is_empty() && key.chars().all(|c| c.is_ascii_digit()) {
            numbered.push(value.replace("\\\\", "\\"));
        }
    }
    values.extend(paths);
    values.extend(numbered);
    values.into_iter().filter(|v| is_absolute(v)).collect()
}

/// Every `"…"` token in order (no escapes: libraryfolders.vdf doubles its
/// backslashes, which the caller undoes).
fn quoted_tokens(content: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut rest = content;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else { break };
        tokens.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    tokens
}

fn is_absolute(value: &str) -> bool {
    let bytes = value.as_bytes();
    value.starts_with('/')
        || value.starts_with("\\\\")
        || (bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/'))
}

/// The Steam folder plus its library folders.
pub fn library_folders(steam: &Path) -> Vec<PathBuf> {
    for manifest in [
        ["steamapps", "libraryfolders.vdf"],
        ["config", "libraryfolders.vdf"],
    ] {
        let Ok(content) = std::fs::read_to_string(steam.join(manifest[0]).join(manifest[1])) else {
            continue;
        };
        let folders = parse_library_folder_paths(&content);
        if !folders.is_empty() {
            let mut out = vec![steam.to_path_buf()];
            for folder in folders {
                let folder = PathBuf::from(folder);
                if !out.contains(&folder) {
                    out.push(folder);
                }
            }
            return out;
        }
    }
    vec![steam.to_path_buf()]
}

/// The value of the first `"key" "value"` pair in a manifest (key
/// case-insensitive).
pub fn manifest_value(content: &str, key: &str) -> Option<String> {
    let lower = key.to_lowercase();
    let bytes = content.as_bytes();
    let mut i = 0;
    // Tokens with backslash escapes, so `\"` stays inside a value.
    let mut tokens: Vec<String> = Vec::new();
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let mut j = i + 1;
            let mut value = Vec::new();
            while j < bytes.len() && bytes[j] != b'"' {
                if bytes[j] == b'\\' && j + 1 < bytes.len() {
                    value.push(bytes[j]);
                    value.push(bytes[j + 1]);
                    j += 2;
                    continue;
                }
                value.push(bytes[j]);
                j += 1;
            }
            tokens.push(String::from_utf8_lossy(&value).into_owned());
            i = j + 1;
        } else {
            i += 1;
        }
    }
    tokens.windows(2).find_map(|pair| {
        (pair[0].to_lowercase() == lower)
            .then(|| pair[1].replace("\\\\", "\\").replace("\\\"", "\""))
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledApp {
    pub app_id: String,
    pub name: Option<String>,
    pub install_directory: PathBuf,
}

const STATE_FULLY_INSTALLED: i64 = 4;

/// The install folder, `<library>/steamapps/common/<installdir>`: never
/// outside it and never `common` itself.
fn install_directory(library: &Path, name: &str) -> Option<PathBuf> {
    let relative = Path::new(name);
    if relative.is_absolute()
        || relative.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        })
        || !relative
            .components()
            .any(|c| matches!(c, Component::Normal(_)))
    {
        return None;
    }
    Some(library.join("steamapps").join("common").join(relative))
}

fn read_installed_app(library: &Path, manifest: &Path, app_id: &str) -> Option<InstalledApp> {
    let content = std::fs::read_to_string(manifest).ok()?;
    if manifest_value(&content, "appid").as_deref() != Some(app_id) {
        return None;
    }
    let flags: i64 = manifest_value(&content, "StateFlags")?
        .trim()
        .parse()
        .ok()?;
    if flags & STATE_FULLY_INSTALLED == 0 {
        return None;
    }
    let directory = install_directory(library, &manifest_value(&content, "installdir")?)?;
    if !directory.is_dir() {
        return None;
    }
    Some(InstalledApp {
        app_id: app_id.to_string(),
        name: manifest_value(&content, "name"),
        install_directory: directory,
    })
}

/// appmanifest_<digits>.acf -> the app id
pub fn app_id_from_manifest(file_name: &str) -> Option<String> {
    let lower = file_name.to_lowercase();
    let digits = lower.strip_prefix("appmanifest_")?.strip_suffix(".acf")?;
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())).then(|| digits.to_string())
}

/// The installed apps of every library (the first library wins for an app).
pub fn installed_apps(libraries: &[PathBuf]) -> Vec<InstalledApp> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for library in libraries {
        let steamapps = library.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(app_id) = app_id_from_manifest(&name) else {
                continue;
            };
            if seen.contains(&app_id) {
                continue;
            }
            if let Some(app) = read_installed_app(library, &entry.path(), &app_id) {
                seen.insert(app_id);
                apps.push(app);
            }
        }
    }
    apps
}

/// The app's manifest in the first library that has it fully installed,
/// with its install folder.
pub fn find_installed_app(app_id: &str, libraries: &[PathBuf]) -> Option<InstalledApp> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    libraries.iter().find_map(|library| {
        let manifest = library
            .join("steamapps")
            .join(format!("appmanifest_{app_id}.acf"));
        read_installed_app(library, &manifest, app_id)
    })
}

/// The apps' install folders: `appmanifest_<id>.acf` with a matching
/// appid and an existing install folder (any state; the first library wins).
pub fn app_install_directories(
    app_ids: &HashSet<String>,
    libraries: &[PathBuf],
) -> HashMap<String, PathBuf> {
    let mut found = HashMap::new();
    let wanted: HashSet<&String> = app_ids
        .iter()
        .filter(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    if wanted.is_empty() {
        return found;
    }
    for library in libraries {
        let Ok(entries) = std::fs::read_dir(library.join("steamapps")) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(app_id) = app_id_from_manifest(&name) else {
                continue;
            };
            if !wanted.contains(&app_id) || found.contains_key(&app_id) {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            if manifest_value(&content, "appid").as_deref() != Some(app_id.as_str()) {
                continue;
            }
            let Some(install) = manifest_value(&content, "installdir")
                .and_then(|name| install_directory(library, &name))
            else {
                continue;
            };
            if install.is_dir() {
                found.insert(app_id, install);
            }
        }
    }
    found
}

/// One app's install folder.
pub fn app_install_directory(app_id: &str, libraries: &[PathBuf]) -> Option<PathBuf> {
    app_install_directories(&HashSet::from([app_id.to_string()]), libraries).remove(app_id)
}

/// [`is_inside`], for absolute paths only.
fn is_inside_install(file: &Path, directory: &Path) -> bool {
    file.is_absolute() && directory.is_absolute() && is_inside(file, directory)
}

/// The app's install folder when the executable lives in it (also after
/// resolving links).
pub fn install_directory_for_executable(
    app_id: &str,
    executable: &Path,
    libraries: &[PathBuf],
) -> Option<PathBuf> {
    let directory = app_install_directory(app_id, libraries)?;
    if !is_inside_install(executable, &directory) {
        return None;
    }
    if let (Ok(real_file), Ok(real_directory)) = (
        std::fs::canonicalize(executable),
        std::fs::canonicalize(&directory),
    ) && !is_inside_install(
        &strip_verbatim(&real_file),
        &strip_verbatim(&real_directory),
    ) {
        return None;
    }
    Some(directory)
}

/// The executable lives in the app's install folder.
pub fn is_steam_app_executable(app_id: &str, executable: &Path, libraries: &[PathBuf]) -> bool {
    install_directory_for_executable(app_id, executable, libraries).is_some()
}

/// `\\?\C:\…` from canonicalize back to `C:\…`.
fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix("\\\\?\\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

/// Digits only, no leading zero, at most 10.
pub fn is_valid_app_id(app_id: &str) -> bool {
    let bytes = app_id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 10
        && bytes[0] != b'0'
        && bytes.iter().all(u8::is_ascii_digit)
}

// ---- appinfo.vdf

const MAGIC_V39: u32 = 0x0756_4427;
const MAGIC_V40: u32 = 0x0756_4428;
const MAGIC_V41: u32 = 0x0756_4429;

#[derive(Clone, Debug, PartialEq)]
pub enum Kv {
    Map(Vec<(String, Kv)>),
    Str(String),
    Int(i64),
    Float(f32),
}

impl Kv {
    fn child(&self, key: &str) -> Option<&Kv> {
        let Kv::Map(items) = self else { return None };
        let lower = key.to_lowercase();
        items
            .iter()
            .find(|(k, _)| k.to_lowercase() == lower)
            .map(|(_, v)| v)
    }
    fn string(&self, key: &str) -> Option<String> {
        let text = match self.child(key)? {
            Kv::Map(_) => return None,
            Kv::Str(s) => s.clone(),
            Kv::Int(i) => i.to_string(),
            Kv::Float(f) => f.to_string(),
        };
        let text = text.trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
    strings: Option<&'a [String]>,
}

impl Cursor<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let slice = self.buf.get(self.pos..self.pos + n)?;
        self.pos += n;
        Some(slice)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn cstring(&mut self) -> Option<String> {
        let rest = self.buf.get(self.pos..)?;
        let end = rest.iter().position(|b| *b == 0)?;
        let text = String::from_utf8_lossy(&rest[..end]).into_owned();
        self.pos += end + 1;
        Some(text)
    }
    fn wide(&mut self) -> Option<String> {
        let mut units = Vec::new();
        loop {
            let b = self.take(2)?;
            let unit = u16::from_le_bytes([b[0], b[1]]);
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        Some(String::from_utf16_lossy(&units))
    }
    fn key(&mut self) -> Option<String> {
        match self.strings {
            Some(table) => {
                let index = self.u32()? as usize;
                table.get(index).cloned()
            }
            None => self.cstring(),
        }
    }
    fn map(&mut self, depth: usize) -> Option<Kv> {
        if depth > 64 {
            return None;
        }
        let mut items = Vec::new();
        loop {
            let kind = self.u8()?;
            if kind == 0x08 || kind == 0x0b {
                return Some(Kv::Map(items));
            }
            let key = self.key()?;
            let value = match kind {
                0x00 => self.map(depth + 1)?,
                0x01 => Kv::Str(self.cstring()?),
                0x05 => Kv::Str(self.wide()?),
                0x02 | 0x04 | 0x06 => {
                    let b = self.take(4)?;
                    Kv::Int(i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i64)
                }
                0x03 => {
                    let b = self.take(4)?;
                    Kv::Float(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                }
                0x07 | 0x0a => {
                    let b = self.take(8)?;
                    let mut a = [0u8; 8];
                    a.copy_from_slice(b);
                    Kv::Int(i64::from_le_bytes(a))
                }
                _ => return None,
            };
            items.push((key, value));
        }
    }
}

/// A binary key-values tree at `offset` (keys from `strings` when the file
/// has a string table).
pub fn parse_binary_kv(buf: &[u8], offset: usize, strings: Option<&[String]>) -> Option<Kv> {
    Cursor {
        buf,
        pos: offset,
        strings,
    }
    .map(0)
}

/// The key string table of newer `appinfo.vdf` files.
pub fn parse_string_table(buf: &[u8]) -> Option<Vec<String>> {
    let count = u32::from_le_bytes(buf.get(..4)?.try_into().ok()?) as usize;
    read_strings(&buf[4..], count)
}

fn read_strings(buf: &[u8], count: usize) -> Option<Vec<String>> {
    let mut cursor = Cursor {
        buf,
        pos: 0,
        strings: None,
    };
    let mut out = Vec::with_capacity(count.min(1 << 20));
    for _ in 0..count {
        out.push(cursor.cstring()?);
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchEntry {
    pub executable: String,
    pub arguments: Option<String>,
    pub kind: Option<String>,
    pub oslist: Vec<String>,
    pub osarch: Option<String>,
    pub betakey: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    pub app_id: String,
    pub kind: Option<String>,
    pub name: Option<String>,
    pub vac_enabled: bool,
    pub launch: Vec<LaunchEntry>,
}

/// The parts of an app's key-values the launch code reads.
pub fn to_app_info(app_id: &str, kv: &Kv) -> AppInfo {
    let root = kv.child("appinfo").unwrap_or(kv);
    let common = root.child("common");
    let launch = root.child("config").and_then(|c| c.child("launch"));
    let mut entries: Vec<(f64, LaunchEntry)> = Vec::new();
    if let Some(Kv::Map(items)) = launch {
        for (key, value) in items {
            let Some(executable) = value.string("executable") else {
                continue;
            };
            let config = value.child("config");
            let oslist = config.and_then(|c| c.string("oslist"));
            entries.push((
                key.parse::<f64>().unwrap_or(f64::NAN),
                LaunchEntry {
                    executable,
                    arguments: value.string("arguments"),
                    kind: value.string("type").map(|t| t.to_lowercase()),
                    oslist: oslist
                        .map(|o| {
                            o.split(',')
                                .map(|s| s.trim().to_lowercase())
                                .filter(|s| !s.is_empty())
                                .collect()
                        })
                        .unwrap_or_default(),
                    osarch: config.and_then(|c| c.string("osarch")),
                    betakey: config.and_then(|c| c.string("betakey")),
                },
            ));
        }
    }
    // By the entries' numeric keys; a stable sort, non-numbers compare equal.
    entries.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    AppInfo {
        app_id: app_id.to_string(),
        kind: common
            .and_then(|c| c.string("type"))
            .map(|t| t.to_lowercase()),
        name: common.and_then(|c| c.string("name")),
        vac_enabled: common
            .and_then(|c| c.child("category"))
            .and_then(|c| c.string("category_8"))
            .as_deref()
            == Some("1"),
        launch: entries.into_iter().map(|(_, e)| e).collect(),
    }
}

pub fn vac_enabled(app_id: &str) -> bool {
    if !is_valid_app_id(app_id) {
        return false;
    }
    if matches!(
        app_id,
        "730" | "440" | "570" | "10" | "240" | "550" | "252490"
    ) {
        return true;
    }
    steam_location()
        .and_then(|steam| read_steam_app_info(&steam, &HashSet::from([app_id.to_string()])).ok())
        .and_then(|infos| infos.get(app_id).map(|info| info.vac_enabled))
        .unwrap_or(false)
}

/// The entries of `app_ids`, skipping the others with seeks.
pub fn read_app_info(
    path: &Path,
    app_ids: &HashSet<String>,
) -> std::io::Result<HashMap<String, AppInfo>> {
    let wanted: HashSet<&String> = app_ids
        .iter()
        .filter(|a| !a.is_empty() && a.chars().all(|c| c.is_ascii_digit()))
        .collect();
    let mut infos = HashMap::new();
    if wanted.is_empty() {
        return Ok(infos);
    }
    let invalid = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut header = [0u8; 16];
    let read = file.read(&mut header)?;
    if read < 8 {
        return Err(invalid("steam-appinfo-truncated"));
    }
    let magic = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let (entries_offset, fixed, table_offset) = match magic {
        MAGIC_V39 => (8u64, 40usize, None),
        MAGIC_V40 => (8, 60, None),
        MAGIC_V41 => {
            if read < 16 {
                return Err(invalid("steam-appinfo-truncated"));
            }
            let mut b = [0u8; 8];
            b.copy_from_slice(&header[8..16]);
            (16, 60, Some(i64::from_le_bytes(b) as u64))
        }
        other => {
            return Err(invalid(&format!(
                "unsupported-steam-appinfo-version:{other:x}"
            )));
        }
    };
    let strings = match table_offset {
        Some(offset) => {
            if offset == 0 || offset >= size {
                return Err(invalid("steam-appinfo-invalid-string-table"));
            }
            file.seek(SeekFrom::Start(offset))?;
            let mut buf = Vec::with_capacity((size - offset) as usize);
            file.read_to_end(&mut buf)?;
            Some(parse_string_table(&buf).ok_or_else(|| invalid("steam-appinfo-string-table"))?)
        }
        None => None,
    };
    let entries_end = table_offset.unwrap_or(size);
    let mut position = entries_offset;
    let mut reader = std::io::BufReader::with_capacity(4 << 20, file);
    reader.seek(SeekFrom::Start(position))?;
    while position + 8 <= entries_end && infos.len() < wanted.len() {
        let mut entry_header = [0u8; 8];
        reader.read_exact(&mut entry_header)?;
        let app_id = u32::from_le_bytes([
            entry_header[0],
            entry_header[1],
            entry_header[2],
            entry_header[3],
        ]);
        let length = u32::from_le_bytes([
            entry_header[4],
            entry_header[5],
            entry_header[6],
            entry_header[7],
        ]) as u64;
        if app_id == 0 {
            break;
        }
        let start = position + 8;
        if start + length > size {
            return Err(invalid("steam-appinfo-truncated"));
        }
        let id = app_id.to_string();
        if wanted.contains(&id) && length as usize > fixed {
            let mut entry = vec![0u8; length as usize];
            reader.read_exact(&mut entry)?;
            if let Some(kv) = parse_binary_kv(&entry, fixed, strings.as_deref()) {
                infos.insert(id.clone(), to_app_info(&id, &kv));
            }
        } else {
            reader.seek_relative(length as i64)?;
        }
        position = start + length;
    }
    Ok(infos)
}

pub fn read_steam_app_info(
    steam: &Path,
    app_ids: &HashSet<String>,
) -> std::io::Result<HashMap<String, AppInfo>> {
    let appcache = steam.join("appcache");
    let legacy = appcache.join("appinfo.vdf");
    let shards = appcache.join("appinfo");
    if !shards.is_dir() {
        return read_app_info(&legacy, app_ids);
    }
    let mut infos = read_app_info_shards(&shards, app_ids);
    let missing: HashSet<String> = app_ids
        .iter()
        .filter(|id| !infos.contains_key(*id))
        .cloned()
        .collect();
    if !missing.is_empty() && legacy.is_file() {
        match read_app_info(&legacy, &missing) {
            Ok(more) => infos.extend(more),
            Err(error) => log::warn!(
                "Failed to read Steam app info from {} {error}",
                legacy.display()
            ),
        }
    }
    Ok(infos)
}

const MAGIC_V42: u32 = 0x0756_442A;
const SHARD_HEADER_SIZE: usize = 44;
const SHARD_BLOB_HASH_SIZE: usize = 20;

pub fn app_info_shard(app_id: u32) -> u8 {
    let mut h = app_id;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    (h & 0xFF) as u8
}

pub fn read_app_info_shards(
    directory: &Path,
    app_ids: &HashSet<String>,
) -> HashMap<String, AppInfo> {
    let mut by_shard: HashMap<u8, HashSet<u32>> = HashMap::new();
    for id in app_ids {
        if let Ok(number) = id.parse::<u32>()
            && is_valid_app_id(id)
        {
            by_shard
                .entry(app_info_shard(number))
                .or_default()
                .insert(number);
        }
    }
    let mut infos = HashMap::new();
    for (shard, wanted) in by_shard {
        let path = directory.join(format!("appinfo_{shard:02x}.vdf"));
        let buf = match std::fs::read(&path) {
            Ok(buf) => buf,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                log::warn!(
                    "Failed to read Steam app info shard {} {error}",
                    path.display()
                );
                continue;
            }
        };
        match parse_app_info_shard(&buf, &wanted) {
            Ok(found) => infos.extend(found),
            Err(error) => log::warn!(
                "Failed to parse Steam app info shard {} {error}",
                path.display()
            ),
        }
    }
    infos
}

pub fn parse_app_info_shard(
    buf: &[u8],
    wanted: &HashSet<u32>,
) -> Result<HashMap<String, AppInfo>, String> {
    let field = |index: usize| -> Option<usize> {
        let start = index * 4;
        let bytes = buf.get(start..start + 4)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
    };
    let truncated = || "steam-appinfo-shard-truncated".to_string();
    let magic = field(0).ok_or_else(truncated)? as u32;
    if magic != MAGIC_V42 {
        return Err(format!("unsupported-steam-appinfo-shard-version:{magic:x}"));
    }
    let header = |index| field(index).ok_or_else(truncated);
    let (apps, index_size, string_count, strings_size, data_size) =
        (header(4)?, header(5)?, header(6)?, header(7)?, header(8)?);
    let index_end = SHARD_HEADER_SIZE
        .checked_add(index_size)
        .ok_or_else(truncated)?;
    let strings_end = index_end.checked_add(strings_size).ok_or_else(truncated)?;
    let data_end = strings_end.checked_add(data_size).ok_or_else(truncated)?;
    if data_end > buf.len() {
        return Err(truncated());
    }
    let mut infos = HashMap::new();
    if apps == 0 || wanted.is_empty() {
        return Ok(infos);
    }
    let strings = read_strings(&buf[index_end..strings_end], string_count)
        .ok_or_else(|| "steam-appinfo-shard-string-table".to_string())?;
    let data = &buf[strings_end..data_end];
    let index = &buf[SHARD_HEADER_SIZE..index_end];
    let word = |at: usize| -> Option<usize> {
        let bytes = index.get(at..at + 4)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
    };
    let mut position = 0;
    for _ in 0..apps {
        let (Some(app_id), Some(offset), Some(size), Some(summary)) = (
            word(position),
            word(position + 4),
            word(position + 8),
            word(position + 12),
        ) else {
            return Err(truncated());
        };
        position = position
            .checked_add(16 + summary)
            .filter(|end| *end <= index.len())
            .ok_or_else(truncated)?;
        let app_id = app_id as u32;
        if !wanted.contains(&app_id) {
            continue;
        }
        let Some(blob) = offset
            .checked_add(size)
            .and_then(|end| data.get(offset..end))
        else {
            log::warn!("Steam app info entry {app_id} points outside its shard's data");
            continue;
        };
        if blob.len() <= SHARD_BLOB_HASH_SIZE {
            continue;
        }
        if let Some(kv) = parse_binary_kv(blob, SHARD_BLOB_HASH_SIZE, Some(&strings)) {
            let id = app_id.to_string();
            infos.insert(id.clone(), to_app_info(&id, &kv));
        }
    }
    Ok(infos)
}

const SKIPPED_LAUNCH_TYPES: [&str; 4] = ["server", "editor", "config", "manual"];

fn launch_type_priority(kind: Option<&str>) -> u64 {
    match kind {
        None | Some("default") => 0,
        Some("none") => 1,
        Some(other) => other
            .strip_prefix("option")
            .and_then(|n| n.parse::<u64>().ok())
            .map_or(10, |n| 1 + n),
    }
}

fn os_tier(oslist: &[String]) -> Option<u8> {
    let native = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    if oslist.iter().any(|o| o == native) {
        return Some(0);
    }
    if oslist.is_empty() {
        return Some(1);
    }
    if cfg!(target_os = "linux") && oslist.iter().any(|o| o == "windows") {
        return Some(1);
    }
    None
}

fn has_url_scheme(executable: &str) -> bool {
    let Some((scheme, _)) = executable.split_once("://") else {
        return false;
    };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// The launch entries this machine can run, best first (64-bit builds
/// only).
pub fn launch_candidates(info: &AppInfo) -> Vec<&LaunchEntry> {
    let is64 = cfg!(target_pointer_width = "64");
    let mut candidates: Vec<(usize, u8, &LaunchEntry)> = info
        .launch
        .iter()
        .enumerate()
        .filter_map(|(i, e)| os_tier(&e.oslist).map(|tier| (i, tier, e)))
        .filter(|(_, _, e)| {
            !SKIPPED_LAUNCH_TYPES.contains(&e.kind.as_deref().unwrap_or(""))
                && !has_url_scheme(&e.executable)
                && !(e.osarch.as_deref() == Some("64") && !is64)
        })
        .collect();
    candidates.sort_by_key(|(i, tier, e)| {
        (
            e.betakey.is_some(),
            *tier,
            launch_type_priority(e.kind.as_deref()),
            is64 && e.osarch.as_deref() == Some("32"),
            *i,
        )
    });
    candidates.into_iter().map(|(_, _, e)| e).collect()
}

/// A launch entry's executable as path segments, quotes and `.` dropped.
pub fn executable_segments(executable: &str) -> Vec<String> {
    let trimmed = executable.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(trimmed);
    unquoted
        .split(['\\', '/'])
        .filter(|s| !s.is_empty() && *s != ".")
        .map(str::to_string)
        .collect()
}

/// The file under `root`, its names matched without case off Windows.
fn resolve_ignoring_case(root: &Path, segments: &[String]) -> Option<PathBuf> {
    let exact = segments.iter().fold(root.to_path_buf(), |p, s| p.join(s));
    if exact.is_file() {
        return Some(exact);
    }
    if cfg!(windows) {
        return None;
    }
    let mut current = root.to_path_buf();
    for segment in segments {
        if segment == ".." {
            return None;
        }
        let lower = segment.to_lowercase();
        let found = std::fs::read_dir(&current).ok()?.flatten().find_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.to_lowercase() == lower).then_some(name)
        })?;
        current = current.join(found);
    }
    current.is_file().then_some(current)
}

/// The first launch candidate that exists in the install folder.
pub fn resolve_executable(info: &AppInfo, install_directory: &Path) -> Option<PathBuf> {
    launch_candidates(info)
        .into_iter()
        .find_map(|candidate| resolve_launch_entry(candidate, install_directory))
}

pub fn launch_executables(info: &AppInfo, install_directory: &Path) -> Vec<PathBuf> {
    launch_candidates(info)
        .into_iter()
        .filter_map(|candidate| resolve_launch_entry(candidate, install_directory))
        .collect()
}

fn resolve_launch_entry(entry: &LaunchEntry, install_directory: &Path) -> Option<PathBuf> {
    let segments = executable_segments(&entry.executable);
    if segments.is_empty() || segments.iter().any(|s| s == "..") {
        return None;
    }
    #[cfg(target_os = "macos")]
    if segments
        .last()
        .and_then(|name| Path::new(name).extension())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
    {
        return resolve_bundle(install_directory, &segments);
    }
    resolve_ignoring_case(install_directory, &segments)
}

/// Mac games often name their bundle (`Game.app`): the program in it, named
/// after the bundle or the only file there.
#[cfg(target_os = "macos")]
fn resolve_bundle(install_directory: &Path, segments: &[String]) -> Option<PathBuf> {
    let name = Path::new(segments.last()?).file_stem()?.to_str()?;
    let inside = |file: &str| {
        let mut path = segments.to_vec();
        path.extend(["Contents".into(), "MacOS".into(), file.to_string()]);
        resolve_ignoring_case(install_directory, &path)
    };
    if let Some(program) = inside(name) {
        return Some(program);
    }
    let folder = segments
        .iter()
        .fold(install_directory.to_path_buf(), |p, s| p.join(s))
        .join("Contents/MacOS");
    let mut files = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file());
    let only = files.next()?;
    files.next().is_none().then_some(only)
}

/// Installed game apps with their launch executable, and the folders of
/// those Steam couldn't name one for (scanned like any other folder).
pub struct InstalledGames {
    pub executables: HashMap<String, String>,
    pub unresolved_directories: Vec<PathBuf>,
}

pub fn installed_games() -> InstalledGames {
    let empty = InstalledGames {
        executables: HashMap::new(),
        unresolved_directories: Vec::new(),
    };
    let Some(steam) = steam_location() else {
        return empty;
    };
    let apps = installed_apps(&library_folders(&steam));
    if apps.is_empty() {
        return empty;
    }
    let ids: HashSet<String> = apps.iter().map(|a| a.app_id.clone()).collect();
    let infos = read_steam_app_info(&steam, &ids).unwrap_or_else(|e| {
        log::error!("[ScanInstalledGames] Failed to read Steam app info: {e}");
        HashMap::new()
    });
    let games: Vec<&InstalledApp> = apps
        .iter()
        .filter(|a| {
            infos
                .get(&a.app_id)
                .and_then(|i| i.kind.as_deref())
                .is_none_or(|k| k == "game")
        })
        .collect();
    let mut executables = HashMap::new();
    let mut unresolved = Vec::new();
    for app in &games {
        match infos
            .get(&app.app_id)
            .and_then(|info| resolve_executable(info, &app.install_directory))
        {
            Some(path) => {
                executables.insert(app.app_id.clone(), path.to_string_lossy().into_owned());
            }
            None => unresolved.push(app.install_directory.clone()),
        }
    }
    log::info!(
        "[ScanInstalledGames] Resolved {} of {} installed Steam games from Steam's app info",
        executables.len(),
        games.len()
    );
    InstalledGames {
        executables,
        unresolved_directories: unresolved,
    }
}

/// `file` is inside `directory` (not equal to it); without case on
/// Windows.
pub fn is_inside(file: &Path, directory: &Path) -> bool {
    let normalize = |p: &Path| {
        let text = p.to_string_lossy().replace('\\', "/");
        let text = text.trim_end_matches('/').to_string();
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    let (file, directory) = (normalize(file), normalize(directory));
    file.len() > directory.len() + 1
        && file.starts_with(&directory)
        && file.as_bytes()[directory.len()] == b'/'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_games_bundle_resolves_to_its_program() {
        let root = std::env::temp_dir().join(format!("hydra-steam-bundle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let program = |path: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"").unwrap();
            path
        };
        let resolve = |executable: &str| {
            let entry = LaunchEntry {
                executable: executable.into(),
                arguments: None,
                kind: None,
                oslist: vec!["macos".into()],
                osarch: None,
                betakey: None,
            };
            resolve_launch_entry(&entry, &root)
        };
        let named = program("Named.app/Contents/MacOS/Named");
        program("Named.app/Contents/MacOS/helper");
        let single = program("Single.app/Contents/MacOS/game-bin");
        program("Unclear.app/Contents/MacOS/one");
        program("Unclear.app/Contents/MacOS/two");
        let plain = program("bin/plain");

        assert_eq!(resolve("Named.app"), Some(named.clone()));
        assert_eq!(resolve("Named.app/Contents/MacOS/Named"), Some(named));
        assert_eq!(resolve("Single.app"), Some(single));
        assert_eq!(resolve("Unclear.app"), None);
        assert_eq!(resolve("Missing.app"), None);
        assert_eq!(resolve("bin\\plain"), Some(plain));
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn shard(app_id: u32, shard_index: u32, executable: &str) -> Vec<u8> {
        let strings = [
            "appinfo",
            "appid",
            "common",
            "type",
            "config",
            "launch",
            "0",
            "executable",
            "oslist",
        ];
        let mut kv = Vec::new();
        let key = |kv: &mut Vec<u8>, kind: u8, name: &str| {
            kv.push(kind);
            let index = strings.iter().position(|s| *s == name).unwrap() as u32;
            kv.extend(index.to_le_bytes());
        };
        let text = |kv: &mut Vec<u8>, value: &str| {
            kv.extend(value.as_bytes());
            kv.push(0);
        };
        key(&mut kv, 0x00, "appinfo");
        key(&mut kv, 0x02, "appid");
        kv.extend(app_id.to_le_bytes());
        key(&mut kv, 0x00, "common");
        key(&mut kv, 0x01, "type");
        text(&mut kv, "Game");
        kv.push(0x08);
        key(&mut kv, 0x00, "config");
        key(&mut kv, 0x00, "launch");
        key(&mut kv, 0x00, "0");
        key(&mut kv, 0x01, "executable");
        text(&mut kv, executable);
        key(&mut kv, 0x00, "config");
        key(&mut kv, 0x01, "oslist");
        text(&mut kv, "windows,linux,macos");
        kv.extend([0x08, 0x08, 0x08, 0x08, 0x08, 0x08]);
        let mut data = vec![0xAB; SHARD_BLOB_HASH_SIZE];
        data.extend(kv);
        let mut index = Vec::new();
        index.extend(app_id.to_le_bytes());
        index.extend(0u32.to_le_bytes());
        index.extend((data.len() as u32).to_le_bytes());
        index.extend(68u32.to_le_bytes());
        index.extend([0u8; 68]);
        let mut table = Vec::new();
        for s in strings {
            table.extend(s.as_bytes());
            table.push(0);
        }
        let mut buf = Vec::new();
        for value in [
            MAGIC_V42,
            1,
            shard_index,
            256,
            1,
            index.len() as u32,
            strings.len() as u32,
            table.len() as u32,
            data.len() as u32,
            0,
            0,
        ] {
            buf.extend(value.to_le_bytes());
        }
        buf.extend(index);
        buf.extend(table);
        buf.extend(data);
        buf
    }

    #[test]
    fn shard_index_matches_steam() {
        assert_eq!(app_info_shard(2_028_850), 0x02);
    }

    #[test]
    fn parses_launch_entry_from_shard() {
        let buf = shard(1_245_620, 0, "game\\Binaries\\Game.exe");
        let infos = parse_app_info_shard(&buf, &HashSet::from([1_245_620])).unwrap();
        let info = &infos["1245620"];
        assert_eq!(info.kind.as_deref(), Some("game"));
        assert_eq!(info.launch.len(), 1);
        assert_eq!(info.launch[0].executable, "game\\Binaries\\Game.exe");
        assert!(
            parse_app_info_shard(&buf, &HashSet::from([10]))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn rejects_truncated_shard() {
        let mut buf = shard(10, 0, "hl.exe");
        buf.truncate(buf.len() - 4);
        assert!(parse_app_info_shard(&buf, &HashSet::from([10])).is_err());
    }

    #[test]
    fn skips_entry_outside_shard_data() {
        let mut buf = shard(10, 0, "hl.exe");
        buf[SHARD_HEADER_SIZE + 4..SHARD_HEADER_SIZE + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(
            parse_app_info_shard(&buf, &HashSet::from([10]))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn reads_shards_from_steam_folder() {
        let steam = std::env::temp_dir().join(format!("hydra-appinfo-{}", std::process::id()));
        let folder = steam.join("appcache").join("appinfo");
        std::fs::create_dir_all(&folder).unwrap();
        let app_id = 1_245_620u32;
        let index = app_info_shard(app_id);
        std::fs::write(
            folder.join(format!("appinfo_{index:02x}.vdf")),
            shard(app_id, index as u32, "Game.exe"),
        )
        .unwrap();
        let infos = read_steam_app_info(&steam, &HashSet::from(["1245620".to_string()])).unwrap();
        let _ = std::fs::remove_dir_all(&steam);
        assert_eq!(infos["1245620"].launch[0].executable, "Game.exe");
    }
}

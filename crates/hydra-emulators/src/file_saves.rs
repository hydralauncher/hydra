//! The PSP / GameCube / Wii file saves (PPSSPP's SAVEDATA folders,
//! Dolphin's GCI files and Wii NAND saves, the data.bin container): finding
//! them, listing them, and the file-save halves of uploads and restores.
//!
//! Restores write only the save they restore: a PPSSPP folder is swapped in
//! with the old one moved to `HYDRA_BACKUPS`, a GCI file keeps a
//! `.hydra-backup-<ms>` copy, and a Wii save is exported for Dolphin's own
//! importer (never written into the NAND).

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use hydra_db::{Db, keys};
use serde_json::{Value, json};

use crate::emulation_saves::{Error, RestoreResult, RestoreTarget, UploadInput};
use crate::memcard::records::SaveRecord;
use crate::memcard::scan::{self, Assets};
use crate::{config, emulation_saves, paths, ra_credentials, sku};

const WII_TMD_TITLE_ID_OFFSET: usize = 0x18c;
const WII_TMD_GROUP_ID_OFFSET: usize = 0x198;

const WII_SAVE_BLOCK_SIZE: usize = 0x40;
const WII_SAVE_BANNER_SIZE: usize = 0x60a0;
const WII_SAVE_ICON_SIZE: usize = 0x1200;
const WII_SAVE_MIN_BANNER_SIZE: usize = 0x72a0;
const WII_SAVE_MAX_BANNER_SIZE: usize = 0xf0a0;
const WII_SAVE_HEADER_SIZE: usize = 0xf0c0;
const WII_SAVE_BACKUP_HEADER_SIZE: usize = 0x80;
const WII_SAVE_FILE_HEADER_SIZE: usize = 0x80;
const WII_SAVE_CERTIFICATE_FOOTER_SIZE: usize = 0x3c0;
const WII_SAVE_DEFAULT_DEVICE_ID: u32 = 0x0403_ac68;
const WII_SAVE_HEADER_MAGIC: u32 = 0x426b_0001;
const WII_SAVE_FILE_MAGIC: u32 = 0x03ad_f17e;
const WII_SAVE_MODE_READ_WRITE: u8 = 0x3f;
const WII_SAVE_SD_KEY: [u8; 16] = [
    0xab, 0x01, 0xb9, 0xd8, 0xe1, 0x62, 0x2b, 0x08, 0xaf, 0xba, 0xd8, 0x4d, 0xbf, 0xc2, 0xa5, 0x5d,
];
const WII_SAVE_INITIAL_IV: [u8; 16] = [
    0x21, 0x67, 0x12, 0xe6, 0xaa, 0x1f, 0x68, 0x9f, 0x95, 0xc5, 0xa2, 0x23, 0x24, 0xdc, 0x6a, 0x98,
];
const WII_SAVE_MD5_BLANKER: [u8; 16] = [
    0x0e, 0x65, 0x37, 0x81, 0x99, 0xbe, 0x45, 0x17, 0xab, 0x06, 0xec, 0x22, 0x45, 0x1a, 0x57, 0x93,
];
const MIN_WII_DATA_BIN_SIZE: u64 = 0xf140;

/// "psp", "gamecube" or "wii"
pub fn is_file_platform(platform: &str) -> bool {
    matches!(platform, "psp" | "gamecube" | "wii")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Discovered {
    pub platform: &'static str,
    pub source_path: PathBuf,
    pub source_label: String,
    pub save_identity: String,
    pub sku: String,
    pub file_count: u32,
    pub size_bytes: f64,
    pub created_at: f64,
    pub modified_at: f64,
    pub metadata: Value,
}

// ---- small helpers ---------------------------------------------------------

fn ms(time: std::io::Result<std::time::SystemTime>) -> Option<f64> {
    let time = time.ok()?;
    let since = time.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(since.as_secs_f64() * 1000.0)
}

/// The creation time, else the status change time.
fn created_ms(meta: &fs::Metadata) -> f64 {
    if let Some(born) = ms(meta.created()).filter(|v| *v > 0.0) {
        return born;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.ctime() as f64 * 1000.0 + meta.ctime_nsec() as f64 / 1e6
    }
    #[cfg(not(unix))]
    {
        0.0
    }
}

fn modified_ms(meta: &fs::Metadata) -> f64 {
    ms(meta.modified()).unwrap_or(0.0)
}

/// Entries sorted by name on Unix; Windows keeps the file system's order.
fn read_dir(dir: &Path) -> Vec<fs::DirEntry> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .map(|it| it.filter_map(Result::ok).collect())
        .unwrap_or_default();
    if !cfg!(windows) {
        entries.sort_by_key(|e| e.file_name());
    }
    entries
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Lexical normalization ("." and ".." segments).
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// ASCII text: each byte with its high bit cleared.
fn ascii(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| (b & 0x7f) as char).collect()
}

fn is_game_id(id: &str) -> bool {
    id.len() == 6
        && id
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn is_game_code(code: &str) -> bool {
    code.len() == 4
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn directory_stats(dir: &Path) -> (u32, f64, f64, f64) {
    let mut file_count = 0;
    let mut size = 0.0;
    let mut created = f64::INFINITY;
    let mut modified: f64 = 0.0;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in read_dir(&current) {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                pending.push(entry.path());
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let Ok(meta) = fs::metadata(entry.path()) else {
                continue;
            };
            file_count += 1;
            size += meta.len() as f64;
            created = created.min(created_ms(&meta));
            modified = modified.max(modified_ms(&meta));
        }
    }
    let now = config::now_ms();
    (
        file_count,
        size,
        if created.is_finite() { created } else { now },
        if modified != 0.0 { modified } else { now },
    )
}

/// The first `key = value` line anywhere (no sections), one pair of
/// matching quotes removed; empty is none.
pub fn parse_ini_value(content: &str, key: &str) -> Option<String> {
    let key = key.to_lowercase();
    for line in content.lines() {
        let Some((name, raw)) = line.split_once('=') else {
            continue;
        };
        if name.trim().to_lowercase() != key {
            continue;
        }
        let raw = raw.trim();
        let quoted = raw.len() >= 2
            && ((raw.starts_with('"') && raw.ends_with('"'))
                || (raw.starts_with('\'') && raw.ends_with('\'')));
        let value = if quoted {
            raw[1..raw.len() - 1].trim()
        } else {
            raw
        };
        return (!value.is_empty()).then(|| value.to_string());
    }
    None
}

// ---- PPSSPP -----------------------------------------------------------------

fn resolve_memstick(config: &Path, configured: &str) -> PathBuf {
    let expanded = match configured.strip_prefix('~') {
        Some(rest) => paths::home().join(rest.trim_start_matches(['/', '\\'])),
        None => PathBuf::from(configured),
    };
    if expanded.is_absolute() {
        expanded
    } else {
        normalize(&config.parent().unwrap_or(Path::new("")).join(expanded))
    }
}

/// The memstick folder ppsspp.ini names first, then every config's
/// conventional `PSP/SAVEDATA`.
pub fn ppsspp_savedata_directory_candidates(executable: &str) -> Vec<PathBuf> {
    let mut directories = Vec::new();
    let mut preferred: Vec<PathBuf> = Vec::new();
    for config_path in ra_credentials::ppsspp_config_candidates(executable) {
        let psp = config_path
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let conventional = psp.join("SAVEDATA");
        directories.push(conventional.clone());
        if let Ok(config) = fs::read_to_string(&config_path) {
            preferred.push(conventional);
            if let Some(configured) = parse_ini_value(&config, "MemStickDirectory") {
                preferred.insert(
                    0,
                    resolve_memstick(&config_path, &configured)
                        .join("PSP")
                        .join("SAVEDATA"),
                );
            }
        }
    }
    unique(preferred.into_iter().chain(directories))
}

fn unique(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for path in paths {
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// DISC_ID, SAVEDATA_DIRECTORY or the folder name, whichever starts with a
/// disc id.
pub fn read_ppsspp_savedata_disc_id(dir: &Path) -> Option<String> {
    let sfo = fs::read(dir.join("PARAM.SFO")).ok()?;
    let candidates = [
        sku::param_sfo_value(&sfo, "DISC_ID"),
        sku::param_sfo_value(&sfo, "SAVEDATA_DIRECTORY"),
        Some(file_name(dir)),
    ];
    candidates.into_iter().flatten().find_map(|candidate| {
        let id: String = sku::lookup_key(&candidate).chars().take(9).collect();
        let b = id.as_bytes();
        (b.len() == 9
            && b[..4].iter().all(u8::is_ascii_uppercase)
            && b[4..].iter().all(u8::is_ascii_digit))
        .then_some(id)
    })
}

fn dedupe(saves: Vec<Discovered>) -> Vec<Discovered> {
    let mut out: Vec<Discovered> = Vec::new();
    for save in saves {
        match out.iter_mut().find(|s| s.source_path == save.source_path) {
            Some(existing) => *existing = save,
            None => out.push(save),
        }
    }
    out
}

fn discover_ppsspp(executable: &str) -> Vec<Discovered> {
    let mut found = Vec::new();
    for root in ppsspp_savedata_directory_candidates(executable) {
        for entry in read_dir(&root) {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let source = root.join(entry.file_name());
            let Some(disc_id) = read_ppsspp_savedata_disc_id(&source) else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let (file_count, size_bytes, created_at, modified_at) = directory_stats(&source);
            found.push(Discovered {
                platform: "psp",
                source_label: file_name(&root),
                source_path: source,
                save_identity: name.clone(),
                sku: disc_id.clone(),
                file_count,
                size_bytes,
                created_at,
                modified_at,
                metadata: json!({
                    "schemaVersion": 1,
                    "artifactFormat": "ppsspp-savedata-zip",
                    "discId": disc_id,
                    "savedataDirectory": name,
                }),
            });
        }
    }
    dedupe(found)
}

// ---- Dolphin: GameCube ------------------------------------------------------

pub fn parse_gci_game_id(header: &[u8]) -> Option<String> {
    let id = ascii(header.get(..6)?).to_uppercase();
    is_game_id(&id).then_some(id)
}

/// The 32-byte name at 0x08, control characters and slashes made "_".
pub fn parse_gci_internal_file_name(header: &[u8]) -> Option<String> {
    let raw = header.get(0x08..0x28)?;
    let raw = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())];
    let text: String = raw.iter().map(|&b| b as char).collect();
    let value = js_trim(&text);
    if value.is_empty() {
        return None;
    }
    Some(
        value
            .chars()
            .map(|c| {
                if (c as u32) < 0x20 || c == '/' || c == '\\' {
                    '_'
                } else {
                    c
                }
            })
            .take(32)
            .collect(),
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{feff}'
        )
    })
}

fn region_from_parts(parts: &[String]) -> &'static str {
    let upper: Vec<String> = parts.iter().map(|p| p.to_uppercase()).collect();
    let has = |name: &str| upper.iter().any(|p| p == name);
    if has("USA") {
        "USA"
    } else if has("JAP") || has("JPN") {
        "JPN"
    } else if has("EUR") {
        "EUR"
    } else if has("KOR") {
        "KOR"
    } else if has("DEV") {
        "DEV"
    } else {
        "unknown"
    }
}

/// Slot B: "card" or "slot", any spaces, `_` or `-`, then "b", anywhere in
/// a part (any case).
fn slot_from_parts(parts: &[String]) -> &'static str {
    let names_b = |part: &str| {
        let lower = part.to_lowercase();
        ["card", "slot"].iter().any(|word| {
            lower.match_indices(word).any(|(at, _)| {
                lower[at + word.len()..]
                    .trim_start_matches([' ', '_', '-'])
                    .starts_with('b')
            })
        })
    };
    if parts.iter().any(|p| names_b(p)) {
        "B"
    } else {
        "A"
    }
}

fn walk_gci_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in read_dir(&current) {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("gci"))
            {
                files.push(path);
            }
        }
    }
    files
}

fn inspect_gci(source: &Path, gc_root: &Path) -> Option<Discovered> {
    use std::io::Read;
    let mut header = [0u8; 0x40];
    fs::File::open(source).ok()?.read_exact(&mut header).ok()?;
    let game_id = parse_gci_game_id(&header)?;
    let internal = parse_gci_internal_file_name(&header)?;
    let meta = fs::metadata(source).ok()?;
    let parts: Vec<String> = source
        .strip_prefix(gc_root)
        .unwrap_or(source)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let slot = slot_from_parts(&parts);
    let region = region_from_parts(&parts);
    Some(Discovered {
        platform: "gamecube",
        source_path: source.to_path_buf(),
        source_label: format!("{region} · Card {slot}"),
        save_identity: format!("{slot}:{region}:{game_id}:{internal}"),
        sku: game_id.clone(),
        file_count: 1,
        size_bytes: meta.len() as f64,
        created_at: created_ms(&meta),
        modified_at: modified_ms(&meta),
        metadata: json!({
            "schemaVersion": 1,
            "artifactFormat": "dolphin-gci",
            "gameId": game_id,
            "slot": slot,
            "region": region,
            "internalFileName": internal,
        }),
    })
}

fn discover_gamecube(executable: &str) -> Vec<Discovered> {
    let mut found = Vec::new();
    for user in ra_credentials::dolphin_user_directory_candidates(executable) {
        let gc_root = user.join("GC");
        for file in walk_gci_files(&gc_root) {
            found.extend(inspect_gci(&file, &gc_root));
        }
    }
    dedupe(found)
}

// ---- Dolphin: Wii -------------------------------------------------------------

fn resolve_nand_root(user: &Path, configured: &str) -> PathBuf {
    let expanded = if let Some(rest) = configured.strip_prefix("~/") {
        paths::home().join(rest)
    } else if configured == "~" {
        paths::home()
    } else {
        PathBuf::from(configured)
    };
    if expanded.is_absolute() {
        expanded
    } else {
        normalize(&user.join(expanded))
    }
}

/// Dolphin.ini's NANDRootPath, then `<user>/Wii`.
fn wii_root_candidates(user: &Path) -> Vec<PathBuf> {
    let mut roots = vec![user.join("Wii")];
    if let Ok(config) = fs::read_to_string(user.join("Config").join("Dolphin.ini"))
        && let Some(configured) = parse_ini_value(&config, "NANDRootPath")
    {
        roots.insert(0, resolve_nand_root(user, &configured));
    }
    unique(roots)
}

/// "52534245" -> RSBE, 0001000052534245.
fn parse_wii_title_directory(name: &str) -> Option<(String, String)> {
    if name.len() != 8 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes = hex_decode(name)?;
    let code = ascii(&bytes).to_uppercase();
    is_game_code(&code).then(|| (format!("00010000{}", name.to_lowercase()), code))
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The code plus title.tmd's group id when the TMD is this title's, else
/// the code.
fn read_wii_game_id(title: &Path, title_id: &str, code: &str) -> String {
    let Ok(tmd) = fs::read(title.join("content").join("title.tmd")) else {
        return code.to_string();
    };
    if tmd.len() < WII_TMD_GROUP_ID_OFFSET + 2 {
        return code.to_string();
    }
    let tmd_title = hex_encode(&tmd[WII_TMD_TITLE_ID_OFFSET..WII_TMD_TITLE_ID_OFFSET + 8]);
    let group = ascii(&tmd[WII_TMD_GROUP_ID_OFFSET..WII_TMD_GROUP_ID_OFFSET + 2]).to_uppercase();
    let game_id = format!("{code}{group}");
    if tmd_title == title_id && is_game_id(&game_id) {
        game_id
    } else {
        code.to_string()
    }
}

fn discover_wii_root(root: &Path) -> Vec<Discovered> {
    let title_root = root.join("title").join("00010000");
    let mut found = Vec::new();
    for entry in read_dir(&title_root) {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((title_id, code)) = parse_wii_title_directory(&name) else {
            continue;
        };
        let title = title_root.join(&name);
        let source = title.join("data");
        if !fs::metadata(source.join("banner.bin")).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let (file_count, size_bytes, created_at, modified_at) = directory_stats(&source);
        let game_id = read_wii_game_id(&title, &title_id, &code);
        found.push(Discovered {
            platform: "wii",
            source_path: source,
            source_label: "Wii NAND".into(),
            save_identity: title_id.clone(),
            sku: game_id.clone(),
            file_count,
            size_bytes,
            created_at,
            modified_at,
            metadata: json!({
                "schemaVersion": 1,
                "artifactFormat": "dolphin-wii-data-bin",
                "titleId": title_id,
                "gameId": game_id,
            }),
        });
    }
    found
}

fn discover_wii(executable: &str) -> Vec<Discovered> {
    let mut found = Vec::new();
    for user in ra_credentials::dolphin_user_directory_candidates(executable) {
        for root in wii_root_candidates(&user) {
            found.extend(discover_wii_root(&root));
        }
    }
    dedupe(found)
}

pub fn discover(platform: &str, executable: &str) -> Vec<Discovered> {
    match platform {
        "psp" => discover_ppsspp(executable),
        "wii" => discover_wii(executable),
        "gamecube" => discover_gamecube(executable),
        _ => Vec::new(),
    }
}

// ---- Wii data.bin -------------------------------------------------------------

/// The data.bin's AES-128-CBC with the SD key, no padding (the container's
/// format, not protection of Hydra data).
fn encrypt_wii(data: &[u8], iv: &[u8; 16]) -> Vec<u8> {
    use cbc::cipher::block_padding::NoPadding;
    use cbc::cipher::{BlockEncryptMut, KeyIvInit};
    cbc::Encryptor::<aes::Aes128>::new(&WII_SAVE_SD_KEY.into(), iv.into())
        .encrypt_padded_vec_mut::<NoPadding>(data)
}

fn put_u32(buf: &mut [u8], at: usize, value: u32) {
    buf[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

/// Every file and folder under the save but the root's banner.bin, paths
/// with "/" and at most 0x40 bytes.
fn collect_wii_entries(data_dir: &Path) -> Result<Vec<(String, PathBuf, bool)>, String> {
    let mut entries = Vec::new();
    let mut pending = vec![data_dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let children = fs::read_dir(&dir).map_err(|e| e.to_string())?;
        let mut children: Vec<fs::DirEntry> = children.filter_map(Result::ok).collect();
        if !cfg!(windows) {
            children.sort_by_key(|e| e.file_name());
        }
        for child in children {
            if dir == data_dir && child.file_name() == "banner.bin" {
                continue;
            }
            let path = child.path();
            let relative = path
                .strip_prefix(data_dir)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if relative.len() > 0x40 {
                return Err(format!("Wii save path is too long: {relative}"));
            }
            let Ok(kind) = child.file_type() else {
                continue;
            };
            if kind.is_dir() {
                entries.push((relative, path.clone(), false));
                pending.push(path);
            } else if kind.is_file() {
                entries.push((relative, path, true));
            }
        }
    }
    Ok(entries)
}

/// The data.bin Dolphin's Wii save importer takes (an empty certificate
/// footer: Dolphin doesn't check it on import).
pub fn build_wii_data_bin(data_dir: &Path, title_id: &str) -> Result<Vec<u8>, String> {
    use md5::Digest;
    let valid_title = title_id.len() == 16
        && title_id[..8].eq_ignore_ascii_case("00010000")
        && title_id.bytes().all(|b| b.is_ascii_hexdigit());
    if !valid_title {
        return Err("Invalid Wii disc title ID".into());
    }
    let banner = fs::read(data_dir.join("banner.bin")).map_err(|e| e.to_string())?;
    let banner_ok = banner.len() >= WII_SAVE_MIN_BANNER_SIZE
        && banner.len() <= WII_SAVE_MAX_BANNER_SIZE
        && (banner.len() - WII_SAVE_BANNER_SIZE) % WII_SAVE_ICON_SIZE == 0;
    if !banner_ok {
        return Err("Wii save banner.bin has an invalid size".into());
    }
    let title = u64::from_str_radix(title_id, 16).map_err(|e| e.to_string())?;

    let mut header = vec![0u8; WII_SAVE_HEADER_SIZE];
    header[..8].copy_from_slice(&title.to_be_bytes());
    put_u32(&mut header, 0x08, banner.len() as u32);
    header[0x0c] = WII_SAVE_MODE_READ_WRITE;
    header[0x0e..0x1e].copy_from_slice(&WII_SAVE_MD5_BLANKER);
    header[0x20..0x20 + banner.len()].copy_from_slice(&banner);
    header[0x27] &= !1;
    let digest = md5::Md5::digest(&header);
    header[0x0e..0x1e].copy_from_slice(&digest);
    let mut out = encrypt_wii(&header, &WII_SAVE_INITIAL_IV);

    let entries = collect_wii_entries(data_dir)?;
    let mut serialized = Vec::new();
    let mut size_of_files = 0usize;
    for (relative, path, is_file) in &entries {
        let mut file_header = vec![0u8; WII_SAVE_FILE_HEADER_SIZE];
        put_u32(&mut file_header, 0, WII_SAVE_FILE_MAGIC);
        file_header[0x08] = WII_SAVE_MODE_READ_WRITE;
        file_header[0x0a] = if *is_file { 1 } else { 2 };
        let name = relative.as_bytes();
        file_header[0x0b..0x0b + name.len().min(0x40)]
            .copy_from_slice(&name[..name.len().min(0x40)]);
        if *is_file {
            let contents = fs::read(path).map_err(|e| e.to_string())?;
            put_u32(&mut file_header, 0x04, contents.len() as u32);
            let aligned = contents.len().div_ceil(WII_SAVE_BLOCK_SIZE) * WII_SAVE_BLOCK_SIZE;
            let mut padded = contents;
            padded.resize(aligned, 0);
            let encrypted = encrypt_wii(&padded, &[0u8; 16]);
            size_of_files += file_header.len() + encrypted.len();
            serialized.push(file_header);
            serialized.push(encrypted);
        } else {
            size_of_files += file_header.len();
            serialized.push(file_header);
        }
    }

    let mut backup = vec![0u8; WII_SAVE_BACKUP_HEADER_SIZE];
    put_u32(&mut backup, 0, 0x70);
    put_u32(&mut backup, 0x04, WII_SAVE_HEADER_MAGIC);
    put_u32(&mut backup, 0x08, WII_SAVE_DEFAULT_DEVICE_ID);
    put_u32(&mut backup, 0x0c, entries.len() as u32);
    put_u32(&mut backup, 0x10, size_of_files as u32);
    put_u32(
        &mut backup,
        0x1c,
        (size_of_files + WII_SAVE_CERTIFICATE_FOOTER_SIZE) as u32,
    );
    backup[0x60..0x68].copy_from_slice(&title.to_be_bytes());
    out.extend(backup);
    for part in serialized {
        out.extend(part);
    }
    out.extend(std::iter::repeat_n(0u8, WII_SAVE_CERTIFICATE_FOOTER_SIZE));
    Ok(out)
}

fn is_safe_archive_entry(entry: &str) -> bool {
    let normalized = entry.replace('\\', "/");
    let drive = normalized.len() >= 3
        && normalized.as_bytes()[0].is_ascii_alphabetic()
        && &normalized[1..3] == ":/";
    !normalized.is_empty()
        && !normalized.starts_with('/')
        && !drive
        && !normalized.split('/').any(|part| part == "..")
}

pub fn archive_entries_belong_to_directory(entries: &[String], directory: &str) -> bool {
    !entries.is_empty()
        && entries.iter().all(|entry| {
            let entry = entry.replace('\\', "/");
            let entry = entry.strip_suffix('/').unwrap_or(&entry);
            is_safe_archive_entry(entry)
                && (entry == directory || entry.starts_with(&format!("{directory}/")))
        })
}

/// `.../private/wii/title/<code>/data.bin`.
pub fn parse_wii_export_path(path: &str) -> Option<(String, String)> {
    let normalized = path.replace('\\', "/");
    let lower = normalized.to_lowercase();
    let rest = lower.strip_suffix("/data.bin")?;
    let code = rest.get(rest.len().checked_sub(4)?..)?;
    let prefix = &rest[..rest.len() - 4];
    if !prefix.ends_with("/private/wii/title/")
        || !code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return None;
    }
    let code = code.to_uppercase();
    let title_id = format!("00010000{}", hex_encode(code.as_bytes()));
    Some((title_id, code))
}

// ---- the saves on this device -----------------------------------------------

/// A shop-details lookup: normalized serial -> entry.
pub type Lookup<'a> = dyn Fn(&[String]) -> HashMap<String, Value> + 'a;

/// The local asset of a serial; Wii serials (4-letter codes) also match a
/// single 6-character serial they start.
fn find_local<'a>(
    index: &'a HashMap<String, Assets>,
    platform: &str,
    raw_sku: &str,
) -> (Option<&'a Assets>, String) {
    let normalized = sku::lookup_key(raw_sku);
    let exact = index.get(&normalized);
    if exact.is_some() || platform != "wii" {
        return (exact, normalized);
    }
    match scan::unique_local_asset_by_prefix(index, &normalized, 6) {
        Some((sku, assets)) => (Some(assets), sku.to_string()),
        None => (None, normalized),
    }
}

/// The platform's saves on this device, matched with the library's
/// LaunchBox games, then the shop details.
pub fn list_local(db: &Db, lookup: &Lookup, platform: &str) -> Vec<SaveRecord> {
    if !is_file_platform(platform) {
        return Vec::new();
    }
    let config = config::get_emulator_config(db, emulation_saves::platform_to_system(platform));
    let Some(executable) = config.executable() else {
        return Vec::new();
    };
    let discovered = discover(platform, executable);
    let index = scan::local_asset_index(db);
    let mut unresolved: Vec<String> = Vec::new();
    for save in &discovered {
        if find_local(&index, platform, &save.sku).0.is_none() && !unresolved.contains(&save.sku) {
            unresolved.push(save.sku.clone());
        }
    }
    let remote = lookup(&unresolved);
    let hostname = gethostname::gethostname().to_string_lossy().into_owned();
    let now = config::now_ms();
    discovered
        .into_iter()
        .map(|save| {
            let (local, local_sku) = find_local(&index, platform, &save.sku);
            let assets = local.cloned().or_else(|| {
                remote
                    .get(&sku::lookup_key(&save.sku))
                    .map(scan::map_entry_to_assets)
            });
            SaveRecord {
                card_file_path: save.source_path.to_string_lossy().into_owned(),
                card_label: save.source_label,
                hostname: (!hostname.is_empty()).then(|| hostname.clone()),
                folder_name: save.save_identity,
                sku: Some(if local.is_some() { local_sku } else { save.sku }),
                object_id: assets.as_ref().map(|a| a.object_id.clone()),
                shop: assets.as_ref().map(|_| "launchbox".to_string()),
                title: assets.as_ref().map(|a| a.title.clone()),
                icon_url: assets.as_ref().and_then(|a| a.icon_url.clone()),
                library_image_url: assets.as_ref().and_then(|a| a.library_image_url.clone()),
                library_hero_image_url: assets
                    .as_ref()
                    .and_then(|a| a.library_hero_image_url.clone()),
                logo_image_url: assets.as_ref().and_then(|a| a.logo_image_url.clone()),
                file_count: save.file_count,
                size_bytes: save.size_bytes,
                created_at: save.created_at,
                modified_at: save.modified_at,
                detected_at: now,
            }
        })
        .collect()
}

// ---- uploads ----------------------------------------------------------------

fn temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("{prefix}{}", suffix()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Six random characters for a temporary folder's name.
fn suffix() -> String {
    uuid::Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(6)
        .collect()
}

/// A recursive copy.
fn copy_dir(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn metadata_str<'a>(metadata: &'a Value, key: &str) -> Option<&'a str> {
    metadata.get(key).and_then(Value::as_str)
}

/// The GCI as is, the Wii data.bin, or PPSSPP's folder zipped (wrapped in
/// its own name).
fn build_artifact(save: &Discovered) -> Result<(Vec<u8>, String), String> {
    let format = metadata_str(&save.metadata, "artifactFormat");
    match save.platform {
        "gamecube" => Ok((
            fs::read(&save.source_path).map_err(|e| e.to_string())?,
            file_name(&save.source_path),
        )),
        "wii" => {
            let title_id = metadata_str(&save.metadata, "titleId")
                .filter(|_| format == Some("dolphin-wii-data-bin"))
                .ok_or("Invalid Dolphin Wii save metadata")?;
            Ok((
                build_wii_data_bin(&save.source_path, title_id)?,
                "data.bin".into(),
            ))
        }
        _ => {
            let directory = metadata_str(&save.metadata, "savedataDirectory")
                .filter(|_| format == Some("ppsspp-savedata-zip"))
                .ok_or("Invalid PPSSPP save metadata")?;
            let temp = temp_dir("hydra-ppsspp-save-")?;
            let result = (|| {
                let name = format!(
                    "{}.zip",
                    crate::memcard::sanitize_file_name(directory)
                        .chars()
                        .take(240)
                        .collect::<String>()
                );
                let archive = temp.join(&name);
                let staging = temp.join("staging");
                fs::create_dir(&staging).map_err(|e| e.to_string())?;
                copy_dir(&save.source_path, &staging.join(directory)).map_err(|e| e.to_string())?;
                hydra_archive::seven_zip::create_zip(&staging, &archive)?;
                Ok((fs::read(&archive).map_err(|e| e.to_string())?, name))
            })();
            let _ = fs::remove_dir_all(&temp);
            result
        }
    }
}

/// A file save's upload: the discovered save matched with a catalogue game
/// (the library's assets, then the shop details), and its artifact.
pub fn upload_input(
    db: &Db,
    lookup: &Lookup,
    platform: &str,
    source_path: &str,
    save_identity: &str,
) -> Result<UploadInput, Error> {
    let config = config::get_emulator_config(db, emulation_saves::platform_to_system(platform));
    let not_found = || Error::Other(format!("Could not find save \"{save_identity}\""));
    let executable = config.executable().ok_or_else(not_found)?;
    let save = discover(platform, executable)
        .into_iter()
        .find(|s| s.source_path == Path::new(source_path) && s.save_identity == save_identity)
        .ok_or_else(not_found)?;

    let index = scan::local_asset_index(db);
    let normalized = sku::lookup_key(&save.sku);
    let remote = if index.contains_key(&normalized) {
        HashMap::new()
    } else {
        lookup(std::slice::from_ref(&save.sku))
    };
    let mut assets = index.get(&normalized).cloned();
    let mut matched = normalized.clone();
    if assets.is_none()
        && platform == "wii"
        && let Some((sku, candidate)) = scan::unique_local_asset_by_prefix(&index, &normalized, 6)
    {
        assets = Some(candidate.clone());
        matched = sku.to_string();
    }
    let assets = assets
        .or_else(|| remote.get(&normalized).map(scan::map_entry_to_assets))
        .ok_or_else(|| {
            Error::Other(format!(
                "Could not map save \"{save_identity}\" to a catalogue game"
            ))
        })?;

    let emulator = emulation_saves::to_emulator(&config.binary)?.to_string();
    let (bytes, file_name) = build_artifact(&save).map_err(Error::Other)?;
    let mut metadata = save.metadata.clone();
    if platform == "wii" && matched.len() == 6 {
        metadata["gameId"] = json!(matched);
    }
    Ok(UploadInput {
        platform: platform.to_string(),
        emulator,
        object_id: Some(assets.object_id.clone()),
        save_identity: save.save_identity.clone(),
        file_name,
        label: if assets.title.is_empty() {
            save.save_identity.clone()
        } else {
            assets.title.clone()
        },
        local_last_modified_at: emulation_saves::iso(save.modified_at),
        bytes,
        metadata: Some(metadata),
    })
}

/// A Wii save's upload: a data.bin Dolphin exported, for the game
/// `object_id` (its 6-character serial when the library knows it).
pub fn wii_upload_input(db: &Db, data_bin: &Path, object_id: &str) -> Result<UploadInput, Error> {
    let (title_id, code) = parse_wii_export_path(&data_bin.to_string_lossy()).ok_or_else(|| {
        Error::Other("Select Dolphin's private/wii/title/<game>/data.bin export".into())
    })?;
    let meta = fs::metadata(data_bin).map_err(|e| Error::Other(e.to_string()))?;
    if !meta.is_file() || meta.len() < MIN_WII_DATA_BIN_SIZE {
        return Err(Error::Other(
            "The selected Wii data.bin is empty or unreadable".into(),
        ));
    }
    let cache: Vec<(String, Value)> = db.entries(keys::GAME_SHOP_CACHE).unwrap_or_default();
    let skus: Vec<String> = cache
        .iter()
        .find(|(key, value)| {
            key.starts_with("launchbox:")
                && value.get("objectId").and_then(Value::as_str) == Some(object_id)
        })
        .and_then(|(_, details)| details.get("skus").and_then(Value::as_array))
        .map(|skus| {
            skus.iter()
                .filter_map(Value::as_str)
                .map(sku::lookup_key)
                .collect()
        })
        .unwrap_or_default();
    let game_id = skus
        .iter()
        .find(|s| s.len() == 6 && s.starts_with(&code))
        .cloned();
    if skus.iter().any(|s| s.len() == 6) && game_id.is_none() {
        return Err(Error::Other(
            "The selected Wii save belongs to a different game".into(),
        ));
    }
    let config = config::get_emulator_config(db, "dolphin");
    let mut metadata = json!({
        "schemaVersion": 1,
        "artifactFormat": "dolphin-wii-data-bin",
        "titleId": title_id,
    });
    if let Some(game_id) = &game_id {
        metadata["gameId"] = json!(game_id);
    }
    Ok(UploadInput {
        platform: "wii".into(),
        emulator: emulation_saves::to_emulator(&config.binary)?.to_string(),
        object_id: Some(object_id.to_string()),
        save_identity: title_id.clone(),
        file_name: format!("{title_id}.bin"),
        label: game_id.unwrap_or(code),
        local_last_modified_at: emulation_saves::iso(modified_ms(&meta)),
        bytes: fs::read(data_bin).map_err(|e| Error::Other(e.to_string()))?,
        metadata: Some(metadata),
    })
}

// ---- restores ----------------------------------------------------------------

fn alnum_no_slash(value: &str) -> bool {
    !value.is_empty() && value != "." && value != ".." && !value.contains(['/', '\\'])
}

fn schema_v1(metadata: &Value, format: &str) -> bool {
    metadata.get("schemaVersion").and_then(Value::as_f64) == Some(1.0)
        && metadata_str(metadata, "artifactFormat") == Some(format)
}

pub fn is_psp_metadata(metadata: &Value) -> bool {
    schema_v1(metadata, "ppsspp-savedata-zip")
        && metadata_str(metadata, "discId").is_some_and(|id| {
            let b = id.as_bytes();
            b.len() == 9
                && b[..4].iter().all(u8::is_ascii_alphabetic)
                && b[4..].iter().all(u8::is_ascii_digit)
        })
        && metadata_str(metadata, "savedataDirectory").is_some_and(alnum_no_slash)
}

pub fn is_gamecube_metadata(metadata: &Value) -> bool {
    schema_v1(metadata, "dolphin-gci")
        && metadata_str(metadata, "gameId")
            .is_some_and(|id| id.len() == 6 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        && metadata_str(metadata, "internalFileName").is_some_and(alnum_no_slash)
        && matches!(metadata_str(metadata, "slot"), Some("A" | "B"))
        && matches!(
            metadata_str(metadata, "region"),
            Some("USA" | "JPN" | "EUR" | "KOR" | "DEV" | "unknown")
        )
}

pub fn is_wii_metadata(metadata: &Value) -> bool {
    schema_v1(metadata, "dolphin-wii-data-bin")
        && metadata_str(metadata, "titleId")
            .is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        && match metadata.get("gameId") {
            None => true,
            Some(Value::String(id)) => {
                id.len() == 6 && id.bytes().all(|b| b.is_ascii_alphanumeric())
            }
            Some(_) => false,
        }
}

fn gamecube_region_directory(region: &str) -> &str {
    match region {
        "JPN" => "JAP",
        "USA" | "EUR" | "KOR" | "DEV" => region,
        _ => "USA",
    }
}

fn prefer_existing(directories: Vec<PathBuf>) -> Vec<PathBuf> {
    let existing: Vec<PathBuf> = directories.iter().filter(|d| d.exists()).cloned().collect();
    if existing.is_empty() {
        directories.into_iter().take(1).collect()
    } else {
        existing
    }
}

/// The folder a Wii save is exported to: `<downloads>/Hydra Wii Saves`.
pub fn wii_export_directory(downloads: &Path) -> PathBuf {
    downloads.join("Hydra Wii Saves")
}

/// Where a file save can be restored (the metadata must be valid).
pub fn restore_targets(
    executable: &str,
    platform: &str,
    metadata: Option<&Value>,
    downloads: &Path,
) -> Vec<RestoreTarget> {
    let Some(metadata) = metadata else {
        return Vec::new();
    };
    let target = |path: PathBuf, label: String| RestoreTarget {
        card_file_path: path.to_string_lossy().into_owned(),
        card_label: label,
    };
    match platform {
        "psp" if is_psp_metadata(metadata) => {
            prefer_existing(ppsspp_savedata_directory_candidates(executable))
                .into_iter()
                .map(|p| target(p, "PPSSPP SAVEDATA".into()))
                .collect()
        }
        "gamecube" if is_gamecube_metadata(metadata) => {
            let region = metadata_str(metadata, "region").unwrap_or_default();
            let slot = metadata_str(metadata, "slot").unwrap_or_default();
            let dirs = ra_credentials::dolphin_user_directory_candidates(executable)
                .into_iter()
                .map(|user| {
                    user.join("GC")
                        .join(gamecube_region_directory(region))
                        .join(format!("Card {slot}"))
                })
                .collect();
            prefer_existing(dirs)
                .into_iter()
                .map(|p| target(p, format!("{region} · Card {slot}")))
                .collect()
        }
        "wii" if is_wii_metadata(metadata) => vec![target(
            wii_export_directory(downloads),
            "Wii data.bin export".into(),
        )],
        _ => Vec::new(),
    }
}

/// The zip checked (one folder, the same disc id), the folder swapped in,
/// the old one kept in `HYDRA_BACKUPS` (put back on failure).
pub fn restore_ppsspp(bytes: &[u8], savedata_root: &Path, metadata: &Value) -> Result<(), String> {
    let directory = metadata_str(metadata, "savedataDirectory").unwrap_or_default();
    let disc_id = metadata_str(metadata, "discId")
        .unwrap_or_default()
        .to_uppercase();
    fs::create_dir_all(savedata_root).map_err(|e| e.to_string())?;
    let temp = savedata_root.join(format!(".hydra-restore-{}", suffix()));
    fs::create_dir(&temp).map_err(|e| e.to_string())?;
    let archive = temp.join("save.zip");
    let extraction = temp.join("extracted");
    let staged = temp.join("staged");
    let backup = savedata_root
        .parent()
        .unwrap_or(savedata_root)
        .join("HYDRA_BACKUPS")
        .join(format!(
            "{directory}-{}-{}",
            config::now_ms() as i64,
            uuid::Uuid::new_v4()
        ));
    let target = savedata_root.join(directory);
    let mut moved = false;
    let result = (|| -> Result<(), String> {
        fs::write(&archive, bytes).map_err(|e| e.to_string())?;
        let entries = hydra_archive::seven_zip::list_files(&archive)?;
        if !archive_entries_belong_to_directory(&entries, directory) {
            return Err("The PPSSPP save archive has an invalid layout".into());
        }
        hydra_archive::seven_zip::extract(&archive, &extraction, &[], &|_| {})?;
        let wrapped = extraction.join(directory);
        if !fs::metadata(&wrapped).map_err(|e| e.to_string())?.is_dir() {
            return Err("The PPSSPP save archive has no savedata directory".into());
        }
        if read_ppsspp_savedata_disc_id(&wrapped).as_deref() != Some(disc_id.as_str()) {
            return Err("The PPSSPP save does not match its metadata".into());
        }
        copy_dir(&wrapped, &staged).map_err(|e| e.to_string())?;
        if target.exists() {
            if let Some(parent) = backup.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::rename(&target, &backup).map_err(|e| e.to_string())?;
            moved = true;
        }
        fs::rename(&staged, &target).map_err(|e| e.to_string())
    })();
    if result.is_err() && moved {
        let _ = fs::remove_dir_all(&target);
        let _ = fs::rename(&backup, &target);
    }
    let _ = fs::remove_dir_all(&temp);
    result
}

/// The GCI checked against its metadata and written under the uploaded
/// name (else `<gameId>-<name>.gci`), the old file kept as
/// `.hydra-backup-<ms>`.
pub fn restore_gamecube(
    bytes: &[u8],
    directory: &Path,
    metadata: &Value,
    source_file_name: Option<&str>,
) -> Result<(), String> {
    let game_id = metadata_str(metadata, "gameId").unwrap_or_default();
    let internal = metadata_str(metadata, "internalFileName").unwrap_or_default();
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let name = source_file_name
        .filter(|name| {
            Path::new(name).file_name().is_some_and(|n| n == *name)
                && name.to_lowercase().ends_with(".gci")
        })
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "{game_id}-{}.gci",
                crate::memcard::sanitize_file_name(internal)
            )
        });
    let target = directory.join(&name);
    let temp = directory.join(format!(".hydra-{}.gci", uuid::Uuid::new_v4()));
    let mut backup = target.clone().into_os_string();
    backup.push(format!(".hydra-backup-{}", config::now_ms() as i64));
    let backup = PathBuf::from(backup);
    let mut backed_up = false;
    let result = (|| -> Result<(), String> {
        fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        let found_id = parse_gci_game_id(&bytes[..bytes.len().min(6)]);
        let found_name = parse_gci_internal_file_name(&bytes[..bytes.len().min(0x40)]);
        if found_id.as_deref() != Some(game_id.to_uppercase().as_str())
            || found_name.as_deref() != Some(internal)
        {
            return Err("The GameCube save does not match its metadata".into());
        }
        match fs::copy(&target, &backup) {
            Ok(_) => {
                backed_up = true;
                fs::remove_file(&target).map_err(|e| e.to_string())?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        fs::rename(&temp, &target).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
        if backed_up {
            let _ = fs::copy(&backup, &target);
            let _ = fs::remove_file(&backup);
        }
    }
    result
}

/// The data.bin written where Dolphin's importer expects an SD card's
/// export (`<dir>/<titleId>-xxxxxx/private/wii/title/<code>/data.bin`),
/// never over an existing file. Answers its path.
pub fn restore_wii_export(
    bytes: &[u8],
    directory: &Path,
    metadata: &Value,
) -> Result<PathBuf, String> {
    let title_id = metadata_str(metadata, "titleId").unwrap_or_default();
    let code = title_id
        .get(8..)
        .and_then(hex_decode)
        .map(|b| ascii(&b))
        .unwrap_or_default();
    if code.len() != 4 || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Invalid Wii save title ID".into());
    }
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let root = directory.join(format!("{title_id}-{}", suffix()));
    fs::create_dir(&root).map_err(|e| e.to_string())?;
    let output = root
        .join("private")
        .join("wii")
        .join("title")
        .join(&code)
        .join("data.bin");
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    use std::io::Write;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)
        .and_then(|mut f| f.write_all(bytes))
        .map_err(|e| e.to_string())?;
    Ok(output)
}

/// The downloaded bytes written for the platform.
pub fn restore_bytes(
    platform: &str,
    bytes: &[u8],
    target: &Path,
    metadata: Option<&Value>,
    source_file_name: Option<&str>,
) -> Result<RestoreResult, String> {
    let metadata = metadata.unwrap_or(&Value::Null);
    match platform {
        "psp" => {
            if !is_psp_metadata(metadata) {
                return Err("Invalid PPSSPP save metadata".into());
            }
            restore_ppsspp(bytes, target, metadata)?;
        }
        "gamecube" => {
            if !is_gamecube_metadata(metadata) {
                return Err("Invalid GameCube save metadata".into());
            }
            restore_gamecube(bytes, target, metadata, source_file_name)?;
        }
        "wii" => {
            if !is_wii_metadata(metadata) {
                return Err("Invalid Wii save metadata".into());
            }
            let location = restore_wii_export(bytes, target, metadata)?;
            return Ok(RestoreResult {
                ok: true,
                reason: Some("manual-import-required"),
                location: Some(location.to_string_lossy().into_owned()),
                ..Default::default()
            });
        }
        _ => return Err("Invalid emulator save restore destination".into()),
    }
    Ok(RestoreResult {
        ok: true,
        ..Default::default()
    })
}

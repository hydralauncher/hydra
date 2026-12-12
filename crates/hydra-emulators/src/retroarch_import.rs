//! The RetroArch ROM import: the folder scan, ROMs inside zip/7z archives,
//! the headerless CRC32, the CRC match through /games/shop-details and the
//! disc reconciliation.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hydra_core::api::{HydraApi, Options};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

use crate::config::{self, RomFolder};
use crate::import::{self, FolderInput, ImportResult, Progress, UnmatchedFile};
use crate::{known, scan};

const SCAN_BAND: f64 = 10.0;
const HASH_BAND: f64 = 60.0;
const ROM_MATCH_CHUNK_SIZE: usize = 100;
const MAX_CONCURRENT_ARCHIVE_INSPECTIONS: usize = 4;
/// The cartridge platforms fit, large hacks included.
pub const MAX_ARCHIVED_ROM_BYTES: u64 = 128 * 1024 * 1024;
const ARCHIVE_LIST_MAX_BYTES: u64 = 8 * 1024 * 1024;
const ARCHIVE_OPERATION_TIMEOUT: Duration = Duration::from_secs(30);
const HASH_CHUNK_BYTES: usize = 1024 * 1024;

// ---- ROM hashes ----

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
}

static CRC_TABLE: [u32; 256] = crc_table();

fn crc_update(mut crc: u32, buffer: &[u8]) -> u32 {
    for &byte in buffer {
        crc = CRC_TABLE[((crc ^ byte as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    crc
}

fn format_crc(crc: u32) -> String {
    format!("{:08X}", crc ^ 0xffff_ffff)
}

/// crc32
pub fn crc32(buffer: &[u8]) -> String {
    format_crc(crc_update(0xffff_ffff, buffer))
}

const INES_MAGIC: [u8; 4] = [0x4e, 0x45, 0x53, 0x1a];
const FDS_MAGIC: [u8; 4] = [0x46, 0x44, 0x53, 0x1a];
const HEADER_SIZE: u64 = 16;
const SMC_COPIER_HEADER_SIZE: u64 = 512;
const N64_Z64_MAGIC: u32 = 0x8037_1240;
const N64_V64_MAGIC: u32 = 0x3780_4012;
const N64_N64_MAGIC: u32 = 0x4012_3780;

#[derive(Clone, Copy, Debug, PartialEq)]
enum N64Order {
    Z64,
    V64,
    N64,
}

fn swap_chunk_in_place(chunk: &mut [u8], order: N64Order) {
    match order {
        N64Order::V64 => {
            for pair in chunk.chunks_exact_mut(2) {
                pair.swap(0, 1);
            }
        }
        N64Order::N64 => {
            for word in chunk.chunks_exact_mut(4) {
                word.reverse();
            }
        }
        N64Order::Z64 => {}
    }
}

/// The header bytes to skip and the N64 byte order.
fn resolve_normalization(head: &[u8], file_size: u64, platform: &str) -> (u64, N64Order) {
    if platform == "nes" && file_size > HEADER_SIZE && head.len() >= 4 {
        let magic = &head[..4];
        if magic == INES_MAGIC || magic == FDS_MAGIC {
            return (HEADER_SIZE, N64Order::Z64);
        }
    }
    if platform == "snes"
        && file_size > SMC_COPIER_HEADER_SIZE
        && file_size % 1024 == SMC_COPIER_HEADER_SIZE
    {
        return (SMC_COPIER_HEADER_SIZE, N64Order::Z64);
    }
    if platform == "n64" && file_size >= 4 && file_size % 4 == 0 && head.len() >= 4 {
        let magic = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        if magic == N64_V64_MAGIC {
            return (0, N64Order::V64);
        }
        if magic == N64_N64_MAGIC {
            return (0, N64Order::N64);
        }
        if magic == N64_Z64_MAGIC {
            return (0, N64Order::Z64);
        }
    }
    (0, N64Order::Z64)
}

pub fn hash_rom_buffer(buffer: &[u8], platform: &str) -> String {
    let (skip, order) = resolve_normalization(buffer, buffer.len() as u64, platform);
    let mut content = buffer[(skip as usize).min(buffer.len())..].to_vec();
    if platform == "n64" {
        swap_chunk_in_place(&mut content, order);
    }
    crc32(&content)
}

/// The headerless-v1 CRC32 of a ROM file or of the one ROM in an archive.
pub fn hash_rom_file(path: &Path, platform: &str, signal: Option<&AtomicBool>) -> Option<String> {
    if cancelled(signal) {
        return None;
    }
    if is_archive(path) {
        let rom = inspect_rom_archive(path, signal)?;
        if rom.platform != platform {
            return None;
        }
        let content = read_archive_entry(path, &rom.name, MAX_ARCHIVED_ROM_BYTES, signal)?;
        if content.len() as u64 != rom.size {
            return None;
        }
        return Some(hash_rom_buffer(&content, platform));
    }
    let mut file = fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let mut head = vec![0u8; HEADER_SIZE.min(size) as usize];
    file.read_exact(&mut head).ok()?;
    let (skip, order) = resolve_normalization(&head, size, platform);
    let swap = platform == "n64" && order != N64Order::Z64;
    let mut crc = 0xffff_ffff;
    let mut position = 0u64;
    // head bytes past the skipped header
    if skip < head.len() as u64 {
        let mut part = head[skip as usize..].to_vec();
        if swap {
            swap_chunk_in_place(&mut part, order);
        }
        crc = crc_update(crc, &part);
    }
    position += head.len() as u64;
    if skip > position {
        use std::io::{Seek, SeekFrom};
        file.seek(SeekFrom::Start(skip)).ok()?;
        position = skip;
    }
    let mut chunk = vec![0u8; HASH_CHUNK_BYTES];
    while position < size {
        if cancelled(signal) {
            return None;
        }
        let target = HASH_CHUNK_BYTES.min((size - position) as usize);
        let mut filled = 0;
        while filled < target {
            match file.read(&mut chunk[filled..target]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(_) => return None,
            }
        }
        if filled == 0 {
            break;
        }
        let view = &mut chunk[..filled];
        if swap {
            swap_chunk_in_place(view, order);
        }
        crc = crc_update(crc, view);
        position += filled as u64;
    }
    Some(format_crc(crc))
}

// ---- ROM archives ----

fn is_archive(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    known::RETROARCH_ARCHIVE_EXTENSIONS
        .iter()
        .any(|ext| lower.ends_with(ext))
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArchiveEntry {
    pub name: String,
    pub size: u64,
    pub encrypted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArchivedRom {
    pub name: String,
    pub size: u64,
    pub platform: &'static str,
}

fn cancelled(signal: Option<&AtomicBool>) -> bool {
    signal.is_some_and(|s| s.load(Ordering::Relaxed))
}

/// Runs a command with an output cap, a timeout and a cancel flag: stdout, or
/// None on a failure.
fn run_capped(
    mut command: Command,
    max_bytes: u64,
    signal: Option<&AtomicBool>,
) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // Drained to the end so a child past the cap never blocks on the pipe.
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut overflow = false;
        let mut buf = [0u8; 64 * 1024];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => return (!overflow).then_some(out),
                Ok(n) => {
                    if overflow || out.len() as u64 + n as u64 > max_bytes {
                        overflow = true;
                        out.clear();
                        continue;
                    }
                    out.extend_from_slice(&buf[..n]);
                }
                Err(_) => return None,
            }
        }
    });
    let deadline = Instant::now() + ARCHIVE_OPERATION_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if Instant::now() > deadline || cancelled(signal) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        let _ = reader.join();
        return None;
    };
    let out = reader.join().ok().flatten()?;
    status.success().then_some(out)
}

/// The archive's entries (`7z l -slt -ba`).
pub fn list_archive_entries(path: &Path, signal: Option<&AtomicBool>) -> Option<Vec<ArchiveEntry>> {
    let mut command = hydra_core::process::shipped(hydra_archive::seven_zip::binary());
    command
        .args(["l", "-slt", "-ba", "-sccUTF-8", "-p-", "--"])
        .arg(path);
    let stdout = run_capped(command, ARCHIVE_LIST_MAX_BYTES, signal)?;
    Some(parse_archive_listing(&String::from_utf8_lossy(&stdout)))
}

fn parse_archive_listing(text: &str) -> Vec<ArchiveEntry> {
    let text = text.replace("\r\n", "\n");
    text.split("\n\n")
        .filter_map(|block| {
            let fields: HashMap<&str, &str> = block
                .lines()
                .filter_map(|line| line.split_once(" = "))
                .collect();
            let name = fields.get("Path").filter(|n| !n.is_empty())?;
            let size: u64 = fields.get("Size")?.parse().ok()?;
            if fields.get("Folder") == Some(&"+")
                || fields.get("Attributes").is_some_and(|a| a.contains('D'))
            {
                return None;
            }
            Some(ArchiveEntry {
                name: name.to_string(),
                size,
                encrypted: fields.get("Encrypted") == Some(&"+"),
            })
        })
        .collect()
}

/// Reads an entry to stdout so archive paths never create files.
pub fn read_archive_entry(
    path: &Path,
    entry: &str,
    max_bytes: u64,
    signal: Option<&AtomicBool>,
) -> Option<Vec<u8>> {
    let mut command = hydra_core::process::shipped(hydra_archive::seven_zip::binary());
    command
        .args(["x", "-so", "-spd", "-p-"])
        .arg(format!("-i!{entry}"))
        .arg("--")
        .arg(path);
    run_capped(command, max_bytes, signal)
}

/// One ROM per archive, never a collection.
pub fn select_archived_rom(entries: &[ArchiveEntry]) -> Option<ArchivedRom> {
    let roms: Vec<ArchivedRom> = entries
        .iter()
        .filter_map(|entry| {
            known::extension_to_platform(&entry.name).map(|platform| (entry, platform))
        })
        .map(|(entry, platform)| ArchivedRom {
            name: entry.name.clone(),
            size: entry.size,
            platform,
        })
        .collect();
    if roms.len() != 1 {
        return None;
    }
    let encrypted = entries
        .iter()
        .find(|e| e.name == roms[0].name)
        .is_some_and(|e| e.encrypted);
    let rom = roms.into_iter().next()?;
    if encrypted || rom.size == 0 || rom.size > MAX_ARCHIVED_ROM_BYTES {
        return None;
    }
    Some(rom)
}

pub fn inspect_rom_archive(path: &Path, signal: Option<&AtomicBool>) -> Option<ArchivedRom> {
    if cancelled(signal) || !is_archive(path) {
        return None;
    }
    select_archived_rom(&list_archive_entries(path, signal)?)
}

/// Inspects the archives, four at a time.
fn inspect_rom_archives(paths: &[String], signal: &AtomicBool) -> Vec<Option<ArchivedRom>> {
    let mut out = vec![None; paths.len()];
    let indices: Vec<usize> = (0..paths.len())
        .filter(|&i| is_archive(Path::new(&paths[i])))
        .collect();
    for batch in indices.chunks(MAX_CONCURRENT_ARCHIVE_INSPECTIONS) {
        if signal.load(Ordering::Relaxed) {
            break;
        }
        let results: Vec<(usize, Option<ArchivedRom>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = batch
                .iter()
                .map(|&i| {
                    let path = &paths[i];
                    scope.spawn(move || (i, inspect_rom_archive(Path::new(path), Some(signal))))
                })
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        for (i, rom) in results {
            out[i] = rom;
        }
    }
    out
}

// ---- the folder scan ----

#[derive(Clone, Debug, PartialEq)]
pub struct ScannedRom {
    pub folder_path: String,
    pub primary_path: String,
    pub name: String,
    pub size_bytes: f64,
    pub platform: &'static str,
    pub archive_entry: Option<String>,
    pub rom_size_bytes: Option<f64>,
}

fn all_rom_extensions() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = known::RETROARCH_PLATFORMS
        .iter()
        .flat_map(|p| known::platform_rom_extensions(p).iter().copied())
        .collect();
    out.extend(known::RETROARCH_ARCHIVE_EXTENSIONS);
    out
}

pub fn scan_folder(folder: &FolderInput, signal: &AtomicBool) -> Vec<ScannedRom> {
    if signal.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let root = Path::new(&folder.path);
    let files = match fs::metadata(root) {
        Ok(meta) if meta.is_file() => vec![scan::CollectedRomFile {
            full_path: folder.path.clone(),
            name: root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            size_bytes: meta.len() as f64,
        }],
        _ => scan::collect_files_by_extension(
            root,
            &all_rom_extensions(),
            folder.scan_subfolders,
            Some(signal),
        ),
    };
    let paths: Vec<String> = files.iter().map(|f| f.full_path.clone()).collect();
    let archives = inspect_rom_archives(&paths, signal);
    let mut roms = Vec::new();
    for (file, archived) in files.into_iter().zip(archives) {
        if signal.load(Ordering::Relaxed) {
            break;
        }
        let Some(platform) = archived
            .as_ref()
            .map(|a| a.platform)
            .or_else(|| known::extension_to_platform(&file.name))
        else {
            continue;
        };
        roms.push(ScannedRom {
            folder_path: folder.path.clone(),
            primary_path: file.full_path,
            name: file.name,
            size_bytes: file.size_bytes,
            platform,
            archive_entry: archived.as_ref().map(|a| a.name.clone()),
            rom_size_bytes: archived.as_ref().map(|a| a.size as f64),
        });
    }
    roms
}

pub fn scan_folders(
    folders: &[FolderInput],
    signal: &AtomicBool,
    mut on_folder: impl FnMut(usize, usize, usize),
) -> Vec<ScannedRom> {
    let mut collected: Vec<ScannedRom> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (index, folder) in folders.iter().enumerate() {
        if signal.load(Ordering::Relaxed) {
            break;
        }
        let roms = scan_folder(folder, signal);
        if signal.load(Ordering::Relaxed) {
            break;
        }
        for rom in roms {
            if seen.insert(rom.primary_path.clone()) {
                collected.push(rom);
            }
        }
        on_folder(index + 1, folders.len(), collected.len());
    }
    collected
}

// ---- the CRC match ----

/// CRC32 (upper case) to the launchbox entry, and whether a batch failed.
pub fn fetch_shop_details_for_hashes(
    api: &HydraApi,
    platform: &str,
    roms: &[Value],
    language: &str,
) -> (HashMap<String, Value>, bool) {
    let mut lookup = HashMap::new();
    let mut failed = false;
    for chunk in roms.chunks(ROM_MATCH_CHUNK_SIZE) {
        let body = json!({
            "shop": "launchbox",
            "platform": platform,
            "hashFormat": "headerless-v1",
            "roms": chunk,
            "language": language,
        });
        match api.post("/games/shop-details", &body, Options::public()) {
            Ok(Value::Array(entries)) => {
                for entry in entries {
                    if entry.get("objectId").and_then(Value::as_str).is_none()
                        || entry.get("data").is_none_or(Value::is_null)
                    {
                        continue;
                    }
                    let hashes = ["matchedCrc32s", "matchedSkus", "skus"]
                        .iter()
                        .find_map(|k| entry.get(*k).and_then(Value::as_array))
                        .cloned()
                        .unwrap_or_default();
                    for hash in hashes.iter().filter_map(Value::as_str) {
                        lookup.insert(hash.trim().to_uppercase(), entry.clone());
                    }
                }
            }
            Ok(_) => {
                failed = true;
                log::error!("Unexpected rom-match response shape for {platform}");
            }
            Err(e) => {
                failed = true;
                log::error!("Failed to fetch rom-match batch for {platform}: {e}");
            }
        }
    }
    eprintln!(
        "RetroArch rom-match result: {platform} sent {} matched {} failed {failed}",
        roms.len(),
        lookup.len()
    );
    (lookup, failed)
}

// ---- disc reconciliation ----

#[derive(Clone, Debug, PartialEq)]
pub struct Reconciliation {
    pub discs: Vec<Value>,
    pub selected_disc_path: Option<String>,
    pub is_deleted: bool,
}

fn disc_path(disc: &Value) -> &str {
    disc.get("path").and_then(Value::as_str).unwrap_or_default()
}

fn build_reconciliation(
    discs: &[Value],
    surviving: Vec<Value>,
    selected: Option<&str>,
) -> Option<Reconciliation> {
    if surviving.len() == discs.len() {
        return None;
    }
    if surviving.is_empty() {
        return Some(Reconciliation {
            discs: discs.to_vec(),
            selected_disc_path: selected.map(str::to_string),
            is_deleted: true,
        });
    }
    let survived = surviving.iter().any(|d| Some(disc_path(d)) == selected);
    Some(Reconciliation {
        discs: surviving,
        selected_disc_path: selected.filter(|_| survived).map(str::to_string),
        is_deleted: false,
    })
}

pub fn reconcile_for_removed_folder(
    discs: &[Value],
    selected: Option<&str>,
    removed: &str,
    remaining: &[String],
) -> Option<Reconciliation> {
    if discs.is_empty()
        || !discs
            .iter()
            .any(|d| import::is_within(disc_path(d), removed))
    {
        return None;
    }
    let covered: Vec<Value> = discs
        .iter()
        .filter(|d| {
            d.get("isExecutable").and_then(Value::as_bool) == Some(true)
                || d.get("recompilationSlug")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
                || remaining.iter().any(|f| import::is_within(disc_path(d), f))
        })
        .cloned()
        .collect();
    build_reconciliation(discs, covered, selected)
}

pub fn reconcile_after_scan(
    discs: &[Value],
    selected: Option<&str>,
    scanned: &[String],
    exists: impl Fn(&str) -> bool,
) -> Option<Reconciliation> {
    let was_scanned = |d: &Value| scanned.iter().any(|f| import::is_within(disc_path(d), f));
    if discs.is_empty() || !discs.iter().any(was_scanned) {
        return None;
    }
    let surviving: Vec<Value> = discs
        .iter()
        .filter(|d| !was_scanned(d) || exists(disc_path(d)))
        .cloned()
        .collect();
    build_reconciliation(discs, surviving, selected)
}

fn sum_disc_sizes(discs: &[Value]) -> Option<f64> {
    let sizes: Vec<u64> = discs
        .iter()
        .filter_map(|d| fs::metadata(disc_path(d)).ok().map(|m| m.len()))
        .collect();
    (!sizes.is_empty()).then(|| sizes.iter().sum::<u64>() as f64)
}

fn apply_reconciliation(db: &Db, key: &str, mut game: Value, reconciled: Reconciliation) {
    let Some(obj) = game.as_object_mut() else {
        return;
    };
    if reconciled.is_deleted {
        obj.insert("isDeleted".into(), json!(true));
    } else {
        let size = sum_disc_sizes(&reconciled.discs);
        obj.insert("discs".into(), Value::Array(reconciled.discs));
        obj.insert(
            "selectedDiscPath".into(),
            json!(reconciled.selected_disc_path),
        );
        obj.insert("romSizeBytes".into(), json!(size));
    }
    if let Err(e) = db.put_in(keys::GAMES, key, &game) {
        log::error!("Could not reconcile RetroArch game {key}: {e}");
    }
}

/// The live RetroArch games: (key, game, discs, selectedDiscPath).
fn retroarch_games(db: &Db) -> Vec<(String, Value)> {
    db.entries::<Value>(keys::GAMES)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, g)| {
            g.get("isDeleted").and_then(Value::as_bool) != Some(true)
                && g.get("shop").and_then(Value::as_str) == Some("launchbox")
                && known::platform_to_retroarch_platform(g.get("platform").and_then(Value::as_str))
                    .is_some()
        })
        .collect()
}

fn discs_of(game: &Value) -> Vec<Value> {
    game.get("discs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

pub fn reconcile_removed_folder(db: &Db, removed: &str, remaining: &[String]) {
    for (key, game) in retroarch_games(db) {
        let discs = discs_of(&game);
        let selected = game.get("selectedDiscPath").and_then(Value::as_str);
        if let Some(r) = reconcile_for_removed_folder(&discs, selected, removed, remaining) {
            apply_reconciliation(db, &key, game, r);
        }
    }
}

fn reconcile_deleted_games(db: &Db, folders: &[FolderInput]) {
    let scanned: Vec<String> = folders.iter().map(|f| f.path.clone()).collect();
    for (key, game) in retroarch_games(db) {
        let discs = discs_of(&game);
        let selected = game.get("selectedDiscPath").and_then(Value::as_str);
        if let Some(r) = reconcile_after_scan(&discs, selected, &scanned, |p| Path::new(p).exists())
        {
            apply_reconciliation(db, &key, game, r);
        }
    }
}

pub fn recompute_platform_counts(db: &Db) {
    let current = config::get_retroarch_config(db);
    let folders: Vec<String> = current.rom_folders.iter().map(|f| f.path.clone()).collect();
    let mut counts: BTreeMap<String, f64> = known::RETROARCH_PLATFORMS
        .iter()
        .map(|p| (p.to_string(), 0.0))
        .collect();
    if !folders.is_empty() {
        for (_, game) in retroarch_games(db) {
            let Some(platform) =
                known::platform_to_retroarch_platform(game.get("platform").and_then(Value::as_str))
            else {
                continue;
            };
            let in_folder = discs_of(&game)
                .iter()
                .any(|d| folders.iter().any(|f| import::is_within(disc_path(d), f)));
            if in_folder {
                *counts.entry(platform.to_string()).or_default() += 1.0;
            }
        }
    }
    config::update_retroarch_config(db, |mut c| {
        c.per_platform_counts = counts;
        c
    });
}

// ---- the import ----

fn ensure_rom_folder_registered(db: &Db, path: &str, scan_subfolders: bool) {
    config::update_retroarch_config(db, |mut current| {
        if current.rom_folders.iter().any(|f| f.path == path) {
            return current;
        }
        current.rom_folders.push(RomFolder {
            id: uuid::Uuid::new_v4().to_string(),
            path: path.to_string(),
            scan_subfolders,
            ..Default::default()
        });
        config::recompute_retroarch_totals(current)
    });
}

fn persist_folder_rollups(db: &Db, folders: &[&FolderInput], rollup: &HashMap<String, (f64, f64)>) {
    config::update_retroarch_config(db, |current| {
        let next: Vec<RomFolder> = folders
            .iter()
            .map(|folder| {
                let existing = current.rom_folders.iter().find(|f| f.path == folder.path);
                let (file_count, size_bytes) =
                    rollup.get(&folder.path).copied().unwrap_or_default();
                RomFolder {
                    id: existing
                        .map(|f| f.id.clone())
                        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                    path: folder.path.clone(),
                    scan_subfolders: folder.scan_subfolders,
                    file_count,
                    size_bytes,
                    last_scan_at: Some(config::now_ms()),
                    ..existing.cloned().unwrap_or_default()
                }
            })
            .collect();
        let mut rom_folders: Vec<RomFolder> = current
            .rom_folders
            .iter()
            .filter(|f| !folders.iter().any(|folder| folder.path == f.path))
            .cloned()
            .collect();
        rom_folders.extend(next);
        config::recompute_retroarch_totals(config::RetroArchConfig {
            rom_folders,
            ..current
        })
    });
}

fn build_rom_disc_list(files: &[(String, String)]) -> Vec<Value> {
    let mut sorted = files.to_vec();
    sorted.sort_by_key(|a| a.1.to_lowercase());
    sorted
        .iter()
        .map(|(path, name)| {
            let label = match name.rfind('.') {
                Some(dot) if dot > 0 => &name[..dot],
                _ => name.as_str(),
            };
            json!({ "path": path, "label": label, "fileName": name, "sku": null })
        })
        .collect()
}

fn band_percent(start: f64, width: f64, processed: usize, total: usize) -> f64 {
    if total == 0 {
        return start + width;
    }
    let ratio = (processed as f64 / total as f64).clamp(0.0, 1.0);
    ((start + width * ratio) * 10.0).round() / 10.0
}

pub fn run_retroarch_import(
    db: &Db,
    api: &HydraApi,
    folders: &[FolderInput],
    language: &str,
    signal: &AtomicBool,
    mut on_progress: impl FnMut(Progress),
) -> ImportResult {
    let is_cancelled = || signal.load(Ordering::Relaxed);
    let cancelled_result = || ImportResult {
        cancelled: true,
        ..Default::default()
    };
    // The folders are listed even when the scan is cancelled.
    for folder in folders {
        ensure_rom_folder_registered(db, &folder.path, folder.scan_subfolders);
    }

    let collected = scan_folders(folders, signal, |scanned, total, kept| {
        on_progress(Progress {
            phase: "scanning",
            processed: scanned,
            total,
            percent: band_percent(0.0, SCAN_BAND, scanned, total),
            current_file: None,
            status: None,
            discovered: kept,
            matched: 0,
            size_bytes: 0.0,
        })
    });
    if is_cancelled() {
        return cancelled_result();
    }
    let total_games = collected.len();

    // hash the ROMs
    let mut hashed: Vec<(ScannedRom, Option<String>)> = Vec::with_capacity(total_games);
    for (index, rom) in collected.into_iter().enumerate() {
        if is_cancelled() {
            break;
        }
        let crc = hash_rom_file(Path::new(&rom.primary_path), rom.platform, Some(signal));
        if is_cancelled() {
            break;
        }
        if crc.is_none() {
            log::warn!(
                "Failed to hash ROM file {} ({})",
                rom.primary_path,
                rom.platform
            );
        }
        let name = rom.name.clone();
        hashed.push((rom, crc));
        on_progress(Progress {
            phase: "scanning",
            processed: index + 1,
            total: total_games,
            percent: band_percent(SCAN_BAND, HASH_BAND, index + 1, total_games),
            current_file: Some(name),
            status: None,
            discovered: total_games,
            matched: 0,
            size_bytes: 0.0,
        });
    }
    if is_cancelled() {
        return cancelled_result();
    }

    // match the ROMs, one request batch per platform
    let mut lookup: HashMap<String, Value> = HashMap::new();
    let mut match_failed = false;
    let mut by_platform: Vec<(&str, Vec<Value>)> = Vec::new();
    for (rom, crc) in &hashed {
        let Some(crc) = crc else { continue };
        let entry = json!({
            "crc32": crc,
            "fileName": rom.archive_entry.as_deref().unwrap_or(&rom.name),
            "sizeBytes": rom.rom_size_bytes.unwrap_or(rom.size_bytes),
            "serial": null,
        });
        match by_platform.iter_mut().find(|(p, _)| *p == rom.platform) {
            Some((_, list)) => list.push(entry),
            None => by_platform.push((rom.platform, vec![entry])),
        }
    }
    for (platform, roms) in &by_platform {
        if is_cancelled() {
            break;
        }
        let (found, failed) = fetch_shop_details_for_hashes(api, platform, roms, language);
        match_failed |= failed;
        lookup.extend(found);
    }
    if is_cancelled() {
        return cancelled_result();
    }

    // gather the matches
    let mut matched_entries: Vec<(String, Value)> = Vec::new();
    let mut discs_by_title: HashMap<String, Vec<(String, String)>> = HashMap::new();
    // object id -> (folder path, size in bytes, platform)
    let mut title_info: HashMap<String, (String, f64, &'static str)> = HashMap::new();
    let mut unmatched_files: Vec<UnmatchedFile> = Vec::new();
    let mut matched_size = 0.0;
    for (index, (rom, crc)) in hashed.iter().enumerate() {
        if is_cancelled() {
            break;
        }
        let entry = crc.as_ref().and_then(|c| lookup.get(c));
        let object_id = entry
            .and_then(|e| e.get("objectId"))
            .and_then(Value::as_str)
            .map(str::to_string);
        match (entry, object_id) {
            (Some(entry), Some(object_id)) => {
                match matched_entries.iter_mut().find(|(id, _)| *id == object_id) {
                    Some(slot) => slot.1 = entry.clone(),
                    None => matched_entries.push((object_id.clone(), entry.clone())),
                }
                let discs = discs_by_title.entry(object_id.clone()).or_default();
                let is_new = !discs.iter().any(|d| d.0 == rom.primary_path);
                if is_new {
                    discs.push((rom.primary_path.clone(), rom.name.clone()));
                    title_info
                        .entry(object_id)
                        .and_modify(|info| info.1 += rom.size_bytes)
                        .or_insert((rom.folder_path.clone(), rom.size_bytes, rom.platform));
                }
                matched_size += rom.size_bytes;
            }
            _ => unmatched_files.push(UnmatchedFile {
                name: rom.name.clone(),
                reason: "unmatched",
            }),
        }
        on_progress(Progress {
            phase: "matching",
            processed: index + 1,
            total: hashed.len(),
            percent: band_percent(
                SCAN_BAND + HASH_BAND,
                100.0 - (SCAN_BAND + HASH_BAND),
                index + 1,
                hashed.len(),
            ),
            current_file: Some(rom.name.clone()),
            status: Some(if entry.is_some() {
                "matched"
            } else {
                "unmatched"
            }),
            discovered: total_games,
            matched: matched_entries.len(),
            size_bytes: matched_size,
        });
    }
    eprintln!(
        "RetroArch import summary: discovered {total_games}, hashed {}, matched titles {}, unmatched {}, match failed {match_failed}",
        hashed.iter().filter(|(_, c)| c.is_some()).count(),
        matched_entries.len(),
        unmatched_files.len()
    );

    // each folder's totals
    let mut rollup: HashMap<String, (f64, f64)> = folders
        .iter()
        .map(|f| (f.path.clone(), (0.0, 0.0)))
        .collect();
    for (folder, size, _) in title_info.values() {
        if let Some(bucket) = rollup.get_mut(folder) {
            bucket.0 += 1.0;
            bucket.1 += size;
        }
    }
    let total_files: f64 = rollup.values().map(|r| r.0).sum();
    let total_size: f64 = rollup.values().map(|r| r.1).sum();
    if is_cancelled() {
        return ImportResult {
            file_count: total_files,
            size_bytes: total_size,
            matched: matched_entries.len(),
            unmatched: unmatched_files.len(),
            unmatched_files,
            cancelled: true,
            ..ImportResult::default()
        };
    }

    // save the matched titles
    for (object_id, entry) in &matched_entries {
        let discs =
            build_rom_disc_list(discs_by_title.get(object_id).map_or(&[][..], Vec::as_slice));
        let info = title_info.get(object_id);
        let default_platform = info.map(|i| known::platform_to_launchbox_name(i.2));
        import::persist_entry(
            db,
            entry,
            language,
            discs,
            default_platform,
            info.map(|i| i.1),
        );
    }
    if match_failed {
        // Keep the previous totals of folders that had some.
        let current = config::get_retroarch_config(db);
        let without_totals: Vec<&FolderInput> = folders
            .iter()
            .filter(|folder| {
                current
                    .rom_folders
                    .iter()
                    .find(|f| f.path == folder.path)
                    .map_or(0.0, |f| f.file_count)
                    == 0.0
            })
            .collect();
        if !without_totals.is_empty() {
            persist_folder_rollups(db, &without_totals, &rollup);
        }
        log::warn!("Keeping previous RetroArch folder totals after a failed match");
    } else {
        let all: Vec<&FolderInput> = folders.iter().collect();
        persist_folder_rollups(db, &all, &rollup);
    }
    reconcile_deleted_games(db, folders);
    recompute_platform_counts(db);
    let ids: Vec<String> = matched_entries.iter().map(|(id, _)| id.clone()).collect();
    import::sync_profile_batch(db, api, &ids, None);

    ImportResult {
        file_count: total_files,
        size_bytes: total_size,
        matched: matched_entries.len(),
        unmatched: unmatched_files.len(),
        unmatched_files,
        cancelled: false,
        ..ImportResult::default()
    }
}

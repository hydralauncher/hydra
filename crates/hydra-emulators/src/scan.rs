//! The games in a ROM folder for one system, with sidecars paired
//! (.cue + .bin, .ccd + .img, .mds + .mdf), disc folders (PS3_GAME,
//! PSP_GAME) and images sniffed for the wrong platform. PS4 games are
//! folder dumps (`eboot.bin` beside `sce_sys`) or game PKGs; their update
//! overlays are skipped and the other PKGs (updates, add-ons) are reported
//! as unsupported.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::known::KnownBinary;
use crate::sku::{self, DiscPlatform};

const MAX_COLLECTED_FILES: usize = 50_000;
const DIR_SIZE_ENTRY_CAP: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub struct ScannedGame {
    pub primary_path: String,
    pub name: String,
    pub size_bytes: f64,
    pub wrong_platform: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ScanResult {
    pub file_count: f64,
    pub size_bytes: f64,
    pub games: Vec<ScannedGame>,
    /// The PS4 PKG files the scan left out.
    pub unsupported_packages: Vec<SkippedPackage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedPackage {
    pub path: String,
    pub reason: &'static str,
}

#[derive(Clone, Debug)]
pub struct ScanProgress {
    pub processed: usize,
    pub total: usize,
    pub current_file: Option<String>,
    pub kept: usize,
}

#[derive(Clone, Debug)]
struct Candidate {
    full_path: PathBuf,
    name: String,
    is_marker_dir: bool,
}

fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot..].to_lowercase(),
        _ => String::new(),
    }
}

fn basename_no_ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

fn matches_extension(name: &str, extensions: &[&str]) -> bool {
    let lower = name.to_lowercase();
    extensions.iter().any(|e| lower.ends_with(e))
}

fn cancelled(signal: Option<&AtomicBool>) -> bool {
    signal.is_some_and(|s| s.load(Ordering::Relaxed))
}

// ---- PS4 folder dumps

/// An update, patch or mod folder laid over a game (`CUSA00001-UPDATE`),
/// never a game of its own.
const PS4_OVERLAY_SUFFIXES: [&str; 3] = ["-UPDATE", "-patch", "-mods"];

fn is_ps4_overlay_directory(dir: &Path) -> bool {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .is_some_and(|name| PS4_OVERLAY_SUFFIXES.iter().any(|s| name.ends_with(s)))
}

/// Case-insensitive on Windows.
fn matches_ps4_entry_name(name: &str, expected: &str) -> bool {
    if cfg!(windows) {
        name.to_lowercase() == expected
    } else {
        name == expected
    }
}

/// An `eboot.bin` file beside a `sce_sys` folder.
fn is_ps4_game_directory(entries: &[fs::DirEntry]) -> bool {
    let has = |expected: &str, dir: bool| {
        entries.iter().any(|entry| {
            entry
                .file_type()
                .is_ok_and(|t| if dir { t.is_dir() } else { t.is_file() })
                && matches_ps4_entry_name(&entry.file_name().to_string_lossy(), expected)
        })
    };
    has("eboot.bin", false) && has("sce_sys", true)
}

/// A game folder is one game (not descended into), an overlay folder is
/// skipped; elsewhere the PKG files are noted and the subfolders queued (the
/// root's always, deeper ones with `scan_subfolders`).
fn collect_ps4_directory(
    dir: &Path,
    entries: &[fs::DirEntry],
    descend: bool,
    candidates: &mut Vec<Candidate>,
    packages: &mut Vec<PathBuf>,
    queue: &mut VecDeque<PathBuf>,
) {
    if is_ps4_overlay_directory(dir) {
        return;
    }
    if is_ps4_game_directory(entries) {
        candidates.push(Candidate {
            full_path: dir.to_path_buf(),
            name: dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            is_marker_dir: true,
        });
        return;
    }
    for entry in entries {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file()
            && entry
                .file_name()
                .to_string_lossy()
                .to_lowercase()
                .ends_with(".pkg")
        {
            packages.push(entry.path());
        } else if kind.is_dir() && descend {
            queue.push_back(entry.path());
        }
    }
}

fn normalize_title_id(title_id: &str) -> String {
    title_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect::<String>()
        .to_uppercase()
}

fn folder_title_id(directory: &Path) -> Option<String> {
    let sfo = directory.join("sce_sys").join("param.sfo");
    crate::param_sfo::read_value(&sfo, "TITLE_ID").map(|t| normalize_title_id(&t))
}

fn keep_ps4_game_pkgs(
    packages: Vec<PathBuf>,
    candidates: &mut Vec<Candidate>,
) -> Vec<SkippedPackage> {
    use crate::ps4_pkg::Kind;
    let installed: std::collections::HashSet<String> = candidates
        .iter()
        .filter(|c| c.is_marker_dir)
        .filter_map(|c| folder_title_id(&c.full_path))
        .collect();
    let mut skipped = Vec::new();
    for pkg in packages {
        let info = crate::ps4_pkg::read_info(&pkg).ok();
        let reason = match &info {
            Some(i) if i.kind == Kind::Patch || (i.kind == Kind::Game && i.is_delta_patch) => {
                Some("update_package")
            }
            Some(i) if i.kind == Kind::Addon => Some("dlc_package"),
            Some(i) if i.kind == Kind::Game => None,
            _ => Some("unsupported_package"),
        };
        if let Some(reason) = reason {
            skipped.push(SkippedPackage {
                path: pkg.to_string_lossy().into_owned(),
                reason,
            });
            continue;
        }
        if info.is_some_and(|i| installed.contains(&normalize_title_id(&i.title_id))) {
            continue;
        }
        let name = pkg
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        candidates.push(Candidate {
            name: name[..name.len().saturating_sub(4)].to_string(),
            full_path: pkg,
            is_marker_dir: false,
        });
    }
    skipped
}

/// The candidates and, for PS4, the PKG files left out.
fn collect_candidates(
    root: &Path,
    binary: &KnownBinary,
    scan_subfolders: bool,
    signal: Option<&AtomicBool>,
) -> (Vec<Candidate>, Vec<SkippedPackage>) {
    let mut candidates = Vec::new();
    let mut packages: Vec<PathBuf> = Vec::new();
    let mut queue: VecDeque<PathBuf> = VecDeque::from([root.to_path_buf()]);
    let mut seen: HashSet<PathBuf> = HashSet::new();
    while let Some(dir) = queue.pop_front() {
        if cancelled(signal) || candidates.len() >= MAX_COLLECTED_FILES {
            break;
        }
        let Ok(real) = fs::canonicalize(&dir) else {
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        // readdir order is the file system's; keep it deterministic
        entries.sort_by_cached_key(|e| e.file_name());
        if binary.system == "ps4" {
            let descend = scan_subfolders || dir == root;
            collect_ps4_directory(
                &dir,
                &entries,
                descend,
                &mut candidates,
                &mut packages,
                &mut queue,
            );
            continue;
        }
        for entry in entries {
            if cancelled(signal) {
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let full = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if binary.rom_directory_markers.contains(&name.as_str()) {
                    let launch = if binary.system == "psp" {
                        dir.clone()
                    } else {
                        full
                    };
                    candidates.push(Candidate {
                        name: launch
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        full_path: launch,
                        is_marker_dir: true,
                    });
                } else if scan_subfolders {
                    queue.push_back(full);
                }
                continue;
            }
            if kind.is_file() && matches_extension(&name, binary.rom_extensions) {
                candidates.push(Candidate {
                    full_path: full,
                    name,
                    is_marker_dir: false,
                });
            }
        }
    }
    let unsupported = keep_ps4_game_pkgs(packages, &mut candidates);
    (candidates, unsupported)
}

struct GameGroup {
    primary: Candidate,
    sidecars: Vec<Candidate>,
}

fn paired_rules(
    group: &[Candidate],
    primary_exts: &[&str],
    pair_rules: &[(&str, &[&str])],
) -> Vec<GameGroup> {
    let m3u: Vec<&Candidate> = group.iter().filter(|f| ext_of(&f.name) == ".m3u").collect();
    if !m3u.is_empty() {
        return m3u
            .into_iter()
            .map(|primary| GameGroup {
                primary: primary.clone(),
                sidecars: Vec::new(),
            })
            .collect();
    }
    let mut sidecar_of: HashMap<PathBuf, Vec<Candidate>> = HashMap::new();
    let mut skipped: HashSet<PathBuf> = HashSet::new();
    for f in group {
        let Some((_, sidecar_exts)) = pair_rules.iter().find(|(e, _)| *e == ext_of(&f.name)) else {
            continue;
        };
        let base = basename_no_ext(&f.name);
        let mut matched = Vec::new();
        for other in group {
            if other.full_path == f.full_path || basename_no_ext(&other.name) != base {
                continue;
            }
            if sidecar_exts.contains(&ext_of(&other.name).as_str()) {
                matched.push(other.clone());
                skipped.insert(other.full_path.clone());
            }
        }
        sidecar_of.insert(f.full_path.clone(), matched);
    }
    let sidecar_exts: HashSet<&str> = pair_rules
        .iter()
        .flat_map(|(_, s)| s.iter().copied())
        .collect();
    let mut out = Vec::new();
    for f in group {
        if skipped.contains(&f.full_path) {
            continue;
        }
        let ext = ext_of(&f.name);
        if primary_exts.contains(&ext.as_str()) {
            out.push(GameGroup {
                primary: f.clone(),
                sidecars: sidecar_of.remove(&f.full_path).unwrap_or_default(),
            });
        } else if sidecar_exts.contains(ext.as_str()) {
            out.push(GameGroup {
                primary: f.clone(),
                sidecars: Vec::new(),
            });
        }
    }
    out
}

const PS1_PRIMARY: [&str; 7] = [".cue", ".ccd", ".mds", ".chd", ".pbp", ".iso", ".ecm"];
const PS1_PAIRS: [(&str, &[&str]); 3] = [
    (".cue", &[".bin"]),
    (".ccd", &[".img", ".sub"]),
    (".mds", &[".mdf"]),
];
const PS2_PRIMARY: [&str; 8] = [
    ".iso", ".chd", ".cso", ".zso", ".gz", ".nrg", ".cue", ".mds",
];
const PS2_PAIRS: [(&str, &[&str]); 2] = [(".cue", &[".bin"]), (".mds", &[".mdf"])];
const PS3_LAUNCHABLE: [&str; 4] = [".iso", ".pkg", ".elf", ".self"];

fn dedup_games(binary: &KnownBinary, files: Vec<Candidate>) -> Vec<GameGroup> {
    let (markers, regular): (Vec<Candidate>, Vec<Candidate>) =
        files.into_iter().partition(|f| f.is_marker_dir);
    let mut by_dir: Vec<(PathBuf, Vec<Candidate>)> = Vec::new();
    for f in regular {
        let parent = f
            .full_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        match by_dir.iter_mut().find(|(d, _)| *d == parent) {
            Some((_, group)) => group.push(f),
            None => by_dir.push((parent, vec![f])),
        }
    }
    let mut games: Vec<GameGroup> = markers
        .into_iter()
        .map(|primary| GameGroup {
            primary,
            sidecars: Vec::new(),
        })
        .collect();
    for (_, group) in by_dir {
        match binary.system {
            "ps1" => games.extend(paired_rules(&group, &PS1_PRIMARY, &PS1_PAIRS)),
            "ps2" => games.extend(paired_rules(&group, &PS2_PRIMARY, &PS2_PAIRS)),
            "ps3" => games.extend(
                group
                    .into_iter()
                    .filter(|f| PS3_LAUNCHABLE.contains(&ext_of(&f.name).as_str()))
                    .map(|primary| GameGroup {
                        primary,
                        sidecars: Vec::new(),
                    }),
            ),
            _ => games.extend(group.into_iter().map(|primary| GameGroup {
                primary,
                sidecars: Vec::new(),
            })),
        }
    }
    games
}

#[derive(PartialEq)]
enum Classification {
    Ok,
    WrongPlatform,
    Skip,
}

const SNIFFABLE: [&str; 7] = [".cue", ".iso", ".img", ".mds", ".ccd", ".bin", ".mdf"];
const PS3_INTERNAL: [&str; 3] = ["eboot.bin", "param.sfo", "ps3_disc.sfb"];

fn classify(candidate: &Candidate, system: &str) -> Classification {
    if candidate.is_marker_dir {
        return Classification::Ok;
    }
    let ext = ext_of(&candidate.name);
    let sniff = || sku::sniff_target(&candidate.full_path).map(|t| sku::sniff_disc_image(&t));
    match system {
        "ps3" => {
            if PS3_INTERNAL.contains(&candidate.name.to_lowercase().as_str()) {
                return Classification::Skip;
            }
            if ext == ".iso" {
                return match sniff() {
                    None | Some(DiscPlatform::Ps3 | DiscPlatform::Unknown) => Classification::Ok,
                    _ => Classification::WrongPlatform,
                };
            }
            if matches!(ext.as_str(), ".pkg" | ".elf" | ".self") {
                Classification::Ok
            } else {
                Classification::Skip
            }
        }
        "psp" => Classification::Ok,
        "dolphin" => {
            if ext == ".wad" || ext == ".wbfs" {
                return Classification::Ok;
            }
            match sniff() {
                None | Some(DiscPlatform::Unknown | DiscPlatform::GameCube | DiscPlatform::Wii) => {
                    Classification::Ok
                }
                _ => Classification::WrongPlatform,
            }
        }
        _ => {
            if !SNIFFABLE.contains(&ext.as_str()) {
                return Classification::Ok;
            }
            match sniff() {
                None | Some(DiscPlatform::Unknown) => Classification::Ok,
                Some(platform) if platform.as_system() == system => Classification::Ok,
                _ => Classification::WrongPlatform,
            }
        }
    }
}

fn file_size(path: &Path) -> Option<f64> {
    fs::metadata(path).ok().map(|m| m.len() as f64)
}

/// Breadth-first, at most 100k entries.
fn dir_size(root: &Path, signal: Option<&AtomicBool>) -> f64 {
    let mut total = 0.0;
    let mut visited = 0usize;
    let mut queue: VecDeque<PathBuf> = VecDeque::from([root.to_path_buf()]);
    let mut seen = HashSet::new();
    while let Some(dir) = queue.pop_front() {
        if cancelled(signal) {
            break;
        }
        let Ok(real) = fs::canonicalize(&dir) else {
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > DIR_SIZE_ENTRY_CAP {
                return total;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                queue.push_back(entry.path());
            } else if kind.is_file() {
                total += file_size(&entry.path()).unwrap_or(0.0);
            }
        }
    }
    total
}

pub fn scan_rom_folder(
    root: &Path,
    binary: &KnownBinary,
    scan_subfolders: bool,
    signal: Option<&AtomicBool>,
    mut on_progress: impl FnMut(ScanProgress),
) -> ScanResult {
    let (candidates, unsupported_packages) =
        collect_candidates(root, binary, scan_subfolders, signal);
    let games = dedup_games(binary, candidates);
    let total = games.len();
    let mut result = ScanResult {
        unsupported_packages,
        ..ScanResult::default()
    };
    on_progress(ScanProgress {
        processed: 0,
        total,
        current_file: None,
        kept: 0,
    });
    for (index, game) in games.into_iter().enumerate() {
        if cancelled(signal) {
            break;
        }
        let classification = classify(&game.primary, binary.system);
        if classification != Classification::Skip {
            let (counted, mut size) = if game.primary.is_marker_dir {
                (1.0, dir_size(&game.primary.full_path, signal))
            } else {
                match file_size(&game.primary.full_path) {
                    Some(size) => (1.0, size),
                    None => (0.0, 0.0),
                }
            };
            for sidecar in &game.sidecars {
                size += file_size(&sidecar.full_path).unwrap_or(0.0);
            }
            if classification == Classification::Ok {
                result.file_count += counted;
                result.size_bytes += size;
            }
            result.games.push(ScannedGame {
                primary_path: game.primary.full_path.to_string_lossy().into_owned(),
                name: game.primary.name.clone(),
                size_bytes: size,
                wrong_platform: classification == Classification::WrongPlatform,
            });
        }
        on_progress(ScanProgress {
            processed: index + 1,
            total,
            current_file: Some(game.primary.name),
            kept: result.games.len(),
        });
    }
    result
}

pub fn count_rom_groups(
    root: &Path,
    binary: &KnownBinary,
    scan_subfolders: bool,
    signal: Option<&AtomicBool>,
) -> usize {
    dedup_games(
        binary,
        collect_candidates(root, binary, scan_subfolders, signal).0,
    )
    .len()
}

#[derive(Clone, Debug)]
pub struct CollectedRomFile {
    pub full_path: String,
    pub name: String,
    pub size_bytes: f64,
}

/// The files with these extensions (RetroArch folders).
pub fn collect_files_by_extension(
    root: &Path,
    extensions: &[&str],
    scan_subfolders: bool,
    signal: Option<&AtomicBool>,
) -> Vec<CollectedRomFile> {
    let mut out = Vec::new();
    let mut queue: VecDeque<PathBuf> = VecDeque::from([root.to_path_buf()]);
    let mut seen = HashSet::new();
    while let Some(dir) = queue.pop_front() {
        if cancelled(signal) || out.len() >= MAX_COLLECTED_FILES {
            break;
        }
        let Ok(real) = fs::canonicalize(&dir) else {
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_cached_key(|e| e.file_name());
        for entry in entries {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if scan_subfolders {
                    queue.push_back(entry.path());
                }
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !kind.is_file() || !matches_extension(&name, extensions) {
                continue;
            }
            out.push(CollectedRomFile {
                full_path: entry.path().to_string_lossy().into_owned(),
                size_bytes: file_size(&entry.path()).unwrap_or(0.0),
                name,
            });
        }
    }
    out
}

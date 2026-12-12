//! Guesses a game's install root from its executable (up to three folders
//! up, scored by typical game files).

use std::path::Path;

const NESTED_EXECUTABLE_DIRS: &[&str] = &[
    "bin", "bin32", "bin64", "binaries", "win32", "win64", "x64", "x86", "game", "runtime",
    "engine",
];

const GAME_ROOT_INDICATORS: &[&str] = &[
    "data",
    "assets",
    "content",
    "paks",
    "pak",
    "resources",
    "localization",
    "languages",
    "saves",
    "mods",
    "dlc",
    "music",
    "sound",
    "sounds",
    "audio",
    "videos",
    "movies",
    "cinematics",
    "textures",
    "shaders",
    "configs",
    "config",
    "settings",
    "plugins",
    "native",
    "managed",
    "mono",
    "dotnet",
    "engine",
    "launcher",
];

const GAME_DATA_EXTENSIONS: &[&str] = &[
    ".pak", ".dat", ".bundle", ".assets", ".forge", ".arc", ".pck", ".vpk", ".wad", ".bsa", ".ba2",
    ".big", ".cpk", ".fsb", ".bank",
];

const UNSAFE_ROOTS: &[&str] = &[
    "program files",
    "program files (x86)",
    "users",
    "windows",
    "system32",
    "appdata",
    "programdata",
    "steamapps",
    "common",
    "desktop",
    "documents",
    "downloads",
];

const GAME_ROOT_FILES: &[&str] = &[
    "steam_api.dll",
    "steam_api64.dll",
    "version.txt",
    "readme.txt",
    "eula.txt",
    "unins000.exe",
    "uninstall.exe",
];

const MAX_UPWARD_LEVELS: usize = 3;

struct Score {
    path: String,
    score: i32,
    has_executable: bool,
}

fn basename(dir: &str) -> String {
    Path::new(dir)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn parent(dir: &str) -> String {
    crate::paths::dirname(dir)
}

fn is_nested_exe_dir(name: &str) -> bool {
    NESTED_EXECUTABLE_DIRS.contains(&name.to_lowercase().as_str())
}

fn is_unsafe(dir: &str) -> bool {
    let last = basename(dir).to_lowercase();
    if UNSAFE_ROOTS.contains(&last.as_str()) {
        return true;
    }
    // path.parse: dir === root (a top-level folder) or the root itself.
    let path = Path::new(dir);
    match path.parent() {
        None => true,
        Some(p) => p.parent().is_none(),
    }
}

fn extension(name: &str) -> Option<&str> {
    let dot = name.rfind('.')?;
    (dot > 0).then(|| &name[dot..])
}

fn score_directory(dir: &str) -> Score {
    let mut score = 0;
    let mut has_executable = false;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if GAME_ROOT_INDICATORS.contains(&name.as_str()) {
                    score += 2;
                }
                if name.ends_with("_data") {
                    score += 3;
                }
                if name == "binaries" || name == "content" {
                    score += 2;
                }
            } else if kind.is_file() {
                if name.ends_with(".exe") {
                    has_executable = true;
                    score += 1;
                }
                if extension(&name).is_some_and(|e| GAME_DATA_EXTENSIONS.contains(&e)) {
                    score += 2;
                }
                if GAME_ROOT_FILES.contains(&name.as_str()) {
                    score += 1;
                }
            }
        }
    }
    Score {
        path: dir.to_string(),
        score,
        has_executable,
    }
}

fn collect_candidates(exe_dir: &str) -> Vec<Score> {
    let mut candidates = Vec::new();
    let mut current = exe_dir.to_string();
    let mut levels = 0;
    while levels <= MAX_UPWARD_LEVELS {
        if is_unsafe(&current) {
            break;
        }
        let score = score_directory(&current);
        let done = score.score >= 3 && score.has_executable;
        let name = basename(&current);
        candidates.push(score);
        if levels == 0 && is_nested_exe_dir(&name) {
            levels += 1;
            current = parent(&current);
            continue;
        }
        if done {
            break;
        }
        let up = parent(&current);
        if up == current {
            break;
        }
        current = up;
        levels += 1;
    }
    candidates
}

pub fn find_game_root_from_exe(exe_path: &str) -> Option<String> {
    let exe_dir = parent(exe_path);
    if is_unsafe(&exe_dir) {
        return None;
    }
    let candidates = collect_candidates(&exe_dir);
    let Some(first) = candidates.first() else {
        return Some(exe_dir);
    };
    let mut best = first;
    for candidate in &candidates {
        let better_with_exe = candidate.score >= 3
            && candidate.has_executable
            && (!best.has_executable || candidate.score > best.score);
        let better_without_exe = !best.has_executable && candidate.score > best.score;
        if better_with_exe || better_without_exe {
            best = candidate;
        }
    }
    if best.score < 2 {
        if is_nested_exe_dir(&basename(&exe_dir)) {
            let up = parent(&exe_dir);
            if !is_unsafe(&up) {
                return Some(up);
            }
        }
        return Some(exe_dir);
    }
    Some(best.path.clone())
}

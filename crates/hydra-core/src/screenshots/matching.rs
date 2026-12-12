//! Which running game owns the foreground window, on Windows and Linux.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

use super::paths::normalize;

/// A running game the foreground window may belong to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameTarget {
    /// The game's LevelDB key, `shop:objectId`.
    pub game_key: String,
    pub shop: String,
    pub object_id: String,
    pub title: String,
    /// The pid of the process Hydra launched the game as.
    pub process_id: Option<u32>,
    /// The game's `executablePath` and `trackingExecutablePaths`.
    pub executable_paths: Vec<String>,
    pub wine_prefix_path: Option<String>,
    pub is_emulator: bool,
}

/// The foreground window's owners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Foreground {
    pub process_id: Option<u32>,
    pub client_process_id: Option<u32>,
}

/// A running process, with what the matching reads from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub exe: Option<String>,
    pub cwd: Option<String>,
    pub environ: Option<HashMap<String, String>>,
}

impl Process {
    fn app_image_path(&self) -> Option<&str> {
        self.environ
            .as_ref()
            .and_then(|env| env.get("APPIMAGE"))
            .map(String::as_str)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

/// Everything [`find_foreground_target`] matches against.
pub struct MatchInput<'a> {
    pub platform: Platform,
    pub targets: &'a [GameTarget],
    pub foreground: Foreground,
    pub processes: &'a [Process],
    /// The NSpid chain of a host pid (/proc/<pid>/status), for sandboxed games.
    pub namespaced_pids: Option<&'a dyn Fn(u32) -> Option<Vec<u32>>>,
}

fn collect_descendants(processes: &[Process], root: u32) -> HashSet<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for process in processes {
        if let Some(parent) = process.parent_pid {
            children.entry(parent).or_default().push(process.pid);
        }
    }
    let mut descendants = HashSet::from([root]);
    let mut queue = VecDeque::from([root]);
    while let Some(current) = queue.pop_front() {
        for child in children.get(&current).into_iter().flatten() {
            if descendants.insert(*child) {
                queue.push_back(*child);
            }
        }
    }
    descendants
}

fn innermost_namespaced_pid(pids: Option<Vec<u32>>) -> Option<u32> {
    pids.filter(|pids| pids.len() > 1)
        .and_then(|pids| pids.last().copied())
}

/// A sandboxed game's window: exactly one host process whose innermost
/// namespaced pid is the window's pid, inside the launched process tree.
pub fn matches_sandboxed_window_process(
    processes: &[Process],
    window_process_id: u32,
    launched_process_id: Option<u32>,
    namespaced_pids: &dyn Fn(u32) -> Option<Vec<u32>>,
) -> bool {
    let Some(launched) = launched_process_id else {
        return false;
    };
    let descendants = collect_descendants(processes, launched);
    let owners: Vec<u32> = processes
        .iter()
        .filter(|p| innermost_namespaced_pid(namespaced_pids(p.pid)) == Some(window_process_id))
        .map(|p| p.pid)
        .collect();
    owners.len() == 1 && descendants.contains(&owners[0])
}

/// A Windows path to compare: trimmed, no `\\?\` prefix, `/` separators
/// without repeats, lowercase.
fn normalize_windows_path(value: &str) -> String {
    let trimmed = value.trim();
    let trimmed = trimmed.strip_prefix("\\\\?\\").unwrap_or(trimmed);
    let mut out = String::with_capacity(trimmed.len());
    let mut last_slash = false;
    for character in trimmed.chars() {
        let character = if character == '\\' { '/' } else { character };
        if character == '/' {
            if last_slash {
                continue;
            }
            last_slash = true;
        } else {
            last_slash = false;
        }
        out.push(character);
    }
    out.to_lowercase()
}

/// Windows: walk up from the foreground process to the launched process or
/// a process running one of the game's executables.
pub fn is_windows_game_foreground_process(
    processes: &[Process],
    foreground_process_id: u32,
    launched_process_id: Option<u32>,
    executable_paths: &[String],
) -> bool {
    let by_pid: HashMap<u32, &Process> = processes.iter().map(|p| (p.pid, p)).collect();
    let executables: HashSet<String> = executable_paths
        .iter()
        .map(|path| normalize_windows_path(path))
        .collect();
    let mut visited = HashSet::new();
    let mut current = Some(foreground_process_id);
    while let Some(pid) = current {
        if !visited.insert(pid) {
            break;
        }
        if Some(pid) == launched_process_id {
            return true;
        }
        let Some(process) = by_pid.get(&pid) else {
            return false;
        };
        if process.exe.as_deref().is_some_and(|exe| {
            !exe.is_empty() && executables.contains(&normalize_windows_path(exe))
        }) {
            return true;
        }
        current = process.parent_pid;
    }
    false
}

fn lower(value: Option<&str>) -> String {
    value.unwrap_or_default().to_lowercase()
}

/// The process runs from the game's folder or is the executable (or its
/// AppImage).
pub fn process_references_executable(process: &Process, executable_path: &str) -> bool {
    let target = executable_path.to_lowercase();
    // "." for a bare file name
    let directory = Path::new(executable_path)
        .parent()
        .map(|p| p.to_string_lossy().to_lowercase())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| ".".into());
    lower(process.cwd.as_deref()) == directory
        || lower(process.exe.as_deref()) == target
        || lower(process.app_image_path()) == target
}

fn normalized_lower(path: &str) -> String {
    normalize(Path::new(path)).to_string_lossy().to_lowercase()
}

/// `STEAM_COMPAT_DATA_PATH` is the Wine prefix, or the folder above its
/// `pfx`.
fn steam_compat_matches_prefix(compat: Option<&str>, prefix: Option<&str>) -> bool {
    let (Some(compat), Some(prefix)) = (
        compat.filter(|c| !c.is_empty()),
        prefix.filter(|p| !p.is_empty()),
    ) else {
        return false;
    };
    let compat = normalized_lower(compat);
    let prefix = normalized_lower(prefix);
    compat == prefix || Path::new(&compat).join("pfx").to_string_lossy() == prefix
}

fn process_matches_wine_prefix(process: &Process, prefix: Option<&str>) -> bool {
    let Some(prefix) = prefix.filter(|p| !p.is_empty()) else {
        return false;
    };
    let env = process.environ.as_ref();
    let wine_prefix = env
        .and_then(|e| e.get("WINEPREFIX"))
        .filter(|v| !v.is_empty());
    let compat = env.and_then(|e| e.get("STEAM_COMPAT_DATA_PATH"));
    wine_prefix.is_some_and(|value| normalized_lower(value) == normalized_lower(prefix))
        || steam_compat_matches_prefix(compat.map(String::as_str), Some(prefix))
}

/// Linux: walk up from the window's process to the launched process, a
/// process running one of the game's executables or one in its Wine prefix.
pub fn is_linux_game_window_process(
    processes: &[Process],
    active_process_id: u32,
    launched_process_id: Option<u32>,
    executable_paths: &[String],
    wine_prefix_path: Option<&str>,
) -> bool {
    let by_pid: HashMap<u32, &Process> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut visited = HashSet::new();
    let mut current = Some(active_process_id).filter(|pid| *pid != 0);
    while let Some(pid) = current {
        if !visited.insert(pid) {
            break;
        }
        if Some(pid) == launched_process_id {
            return true;
        }
        let Some(process) = by_pid.get(&pid) else {
            return false;
        };
        if executable_paths
            .iter()
            .any(|path| process_references_executable(process, path))
            || process_matches_wine_prefix(process, wine_prefix_path)
        {
            return true;
        }
        current = process.parent_pid.filter(|pid| *pid != 0);
    }
    false
}

fn matches_windows_target(input: &MatchInput, target: &GameTarget) -> bool {
    input.foreground.process_id.is_some_and(|pid| {
        is_windows_game_foreground_process(
            input.processes,
            pid,
            target.process_id,
            &target.executable_paths,
        )
    })
}

fn matches_linux_pid(input: &MatchInput, target: &GameTarget, pid: Option<u32>) -> bool {
    pid.is_some_and(|pid| {
        is_linux_game_window_process(
            input.processes,
            pid,
            target.process_id,
            &target.executable_paths,
            target.wine_prefix_path.as_deref(),
        )
    })
}

fn matches_linux_target(input: &MatchInput, target: &GameTarget) -> bool {
    let foreground = input.foreground;
    if matches_linux_pid(input, target, foreground.process_id)
        || matches_linux_pid(input, target, foreground.client_process_id)
    {
        return true;
    }
    if foreground.client_process_id.is_none() {
        if let (Some(pid), Some(lookup)) = (foreground.process_id, input.namespaced_pids) {
            return matches_sandboxed_window_process(
                input.processes,
                pid,
                target.process_id,
                lookup,
            );
        }
    }
    false
}

fn owns_foreground_process(input: &MatchInput, target: &GameTarget) -> bool {
    let owner = input
        .foreground
        .client_process_id
        .or(input.foreground.process_id);
    match (owner, target.process_id) {
        (Some(owner), Some(launched)) => {
            collect_descendants(input.processes, launched).contains(&owner)
        }
        _ => false,
    }
}

/// The only target, or the only one Hydra launched.
pub fn find_sole_launched_target(targets: &[GameTarget]) -> Option<usize> {
    if targets.len() == 1 {
        return Some(0);
    }
    let launched: Vec<usize> = targets
        .iter()
        .enumerate()
        .filter(|(_, t)| t.process_id.is_some())
        .map(|(i, _)| i)
        .collect();
    (launched.len() == 1).then(|| launched[0])
}

/// The foreground window belongs to the process Hydra launched the game as.
pub fn is_launched_foreground_process(target: &GameTarget, foreground: Foreground) -> bool {
    target.process_id.is_some_and(|pid| {
        foreground.process_id == Some(pid) || foreground.client_process_id == Some(pid)
    })
}

/// The index of the target that owns the foreground window.
pub fn find_foreground_target(input: &MatchInput) -> Option<usize> {
    let matches = |target: &GameTarget| match input.platform {
        Platform::Windows => matches_windows_target(input, target),
        Platform::Linux => matches_linux_target(input, target),
    };
    let candidates: Vec<usize> = input
        .targets
        .iter()
        .enumerate()
        .filter(|(_, target)| matches(target))
        .map(|(i, _)| i)
        .collect();
    if candidates.len() <= 1 {
        return candidates.first().copied();
    }
    let owners: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|i| owns_foreground_process(input, &input.targets[*i]))
        .collect();
    if !owners.is_empty() {
        return (owners.len() == 1).then(|| owners[0]);
    }
    let subset: Vec<GameTarget> = candidates
        .iter()
        .map(|i| input.targets[*i].clone())
        .collect();
    find_sole_launched_target(&subset).map(|i| candidates[i])
}

/// The pids on the NSpid line of /proc/<pid>/status.
pub fn parse_namespaced_pids(status: &str) -> Option<Vec<u32>> {
    let line = status.lines().find(|line| line.starts_with("NSpid:"))?;
    let pids: Vec<u32> = line["NSpid:".len()..]
        .split_whitespace()
        .filter_map(|value| value.parse::<u32>().ok())
        .filter(|pid| *pid > 0)
        .collect();
    (!pids.is_empty()).then_some(pids)
}

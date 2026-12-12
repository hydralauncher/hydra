//! The parameters `legendary launch --json` returns, and the process proof of
//! a managed launch (the captured PID and its descendants inside the install
//! folder; a matching file name elsewhere is not evidence).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::error::{EpicError, Result};
use crate::library::compare_epic_strings;
use crate::paths;
use crate::protocol::is_record;

pub const DETECTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
pub struct LaunchParameters {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub working_directory: PathBuf,
}

fn arguments(value: Option<&Value>) -> Option<Vec<String>> {
    value?
        .as_array()?
        .iter()
        .map(|a| a.as_str().filter(|s| !s.contains('\0')).map(str::to_string))
        .collect()
}

fn env_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The launch parameters on Windows (paths compare as Windows does).
pub fn parse_launch_parameters(
    input: &Value,
    install_path: &Path,
    expected_executable: &Path,
) -> Result<LaunchParameters> {
    parse_launch_parameters_with(input, install_path, expected_executable, false)
}

/// `windows_manifest_paths` (a Windows build on Linux) also accepts the
/// expected executable spelled in another case.
pub fn parse_launch_parameters_with(
    input: &Value,
    install_path: &Path,
    expected_executable: &Path,
    windows_manifest_paths: bool,
) -> Result<LaunchParameters> {
    let response = || EpicError::new("invalid-response");
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    let (Some(directory), Some(executable), Some(cwd)) = (
        text("game_directory"),
        text("game_executable"),
        text("working_directory"),
    ) else {
        return Err(response());
    };
    let launch_command = arguments(input.get("launch_command")).ok_or_else(response)?;
    let game = arguments(input.get("game_parameters")).ok_or_else(response)?;
    let user = arguments(input.get("user_parameters")).ok_or_else(response)?;
    let egl = arguments(input.get("egl_parameters")).ok_or_else(response)?;
    let environment = input
        .get("environment")
        .filter(|e| is_record(e))
        .ok_or_else(response)?;
    if !is_record(input) || !launch_command.is_empty() {
        return Err(response());
    }
    let resolved_directory = paths::normalize(Path::new(directory));
    let separator = std::path::MAIN_SEPARATOR_STR;
    let resolved_executable =
        paths::resolve(&resolved_directory, &executable.replace('\\', separator));
    let resolved_cwd = paths::normalize(Path::new(cwd));
    if !Path::new(directory).is_absolute()
        || !Path::new(cwd).is_absolute()
        || !paths::contained(install_path, &resolved_directory, true)
        || !paths::contained(install_path, &resolved_cwd, true)
        || (!paths::same(expected_executable, &resolved_executable)
            && (!windows_manifest_paths
                || expected_executable.to_string_lossy().to_lowercase()
                    != resolved_executable.to_string_lossy().to_lowercase()))
    {
        return Err(EpicError::new("invalid-path"));
    }
    let mut env = Vec::new();
    for (name, value) in environment.as_object().into_iter().flatten() {
        let Some(value) = value.as_str().filter(|v| !v.contains('\0')) else {
            return Err(response());
        };
        // Managed config never accepts Legendary wrappers or preload injection.
        if !env_name(name)
            || [
                "LEGENDARY_WRAPPER_EXE",
                "LD_PRELOAD",
                "DYLD_INSERT_LIBRARIES",
            ]
            .contains(&name.as_str())
        {
            return Err(response());
        }
        env.push((name.clone(), value.to_string()));
    }
    Ok(LaunchParameters {
        executable: resolved_executable,
        working_directory: resolved_cwd,
        environment: env,
        args: game.into_iter().chain(user).chain(egl).collect(),
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProcessNode {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub exe: Option<String>,
    /// Linux: the kernel start ticks (text, no precision loss).
    pub start_time: Option<String>,
    /// Linux: HYDRA_EPIC_INVOCATION_ID of the process.
    pub invocation_id: Option<String>,
    /// Linux: the canonical WINEPREFIX / STEAM_COMPAT_DATA_PATH.
    pub wine_prefix_path: Option<String>,
    /// Linux: the Windows executable a Wine process runs, when proven.
    pub pe_executable_path: Option<String>,
    /// Linux: whether the /proc inspection completed.
    pub inspection_complete: Option<bool>,
}

/// What a Linux launch's processes carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinuxProcessContext {
    pub invocation_id: String,
    pub wine_prefix_path: PathBuf,
    pub root_start_time: Option<String>,
}

/// Wine services that never write saves (in the prefix's `windows`).
const INFRASTRUCTURE_PE_NAMES: &[&str] = &[
    "services.exe",
    "winedevice.exe",
    "plugplay.exe",
    "rpcss.exe",
    "svchost.exe",
    "explorer.exe",
    "conhost.exe",
];
/// Overlays that can outlive the game (anywhere in the prefix).
const OVERLAY_PE_NAMES: &[&str] = &[
    "eosoverlayrenderer-win64-shipping.exe",
    "eosoverlayrenderer-win32-shipping.exe",
    "gameoverlayui.exe",
];

/// PID ancestry from the launched process is evidence; any executable in the
/// folder is not. On Linux the evidence is the launch's invocation marker,
/// its prefix and the start ticks.
pub struct ProcessTracker {
    root: u32,
    install_path: PathBuf,
    observed: HashMap<u32, PathBuf>,
    linux: Option<LinuxProcessContext>,
    linux_observed: HashMap<u32, String>,
}

/// scan(): `complete` is false when a close can't be proven yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Scan {
    pub complete: bool,
    pub paths: Vec<PathBuf>,
}

impl ProcessTracker {
    pub fn new(root: u32, install_path: &Path) -> Self {
        ProcessTracker {
            root,
            install_path: install_path.to_path_buf(),
            observed: HashMap::new(),
            linux: None,
            linux_observed: HashMap::new(),
        }
    }

    /// A Linux launch's tracker.
    pub fn new_linux(root: u32, install_path: &Path, context: LinuxProcessContext) -> Self {
        ProcessTracker {
            linux: Some(context),
            ..ProcessTracker::new(root, install_path)
        }
    }

    fn descendant(&self, process: &ProcessNode, by_pid: &HashMap<u32, &ProcessNode>) -> bool {
        let mut visited = std::collections::HashSet::new();
        let mut current = Some(process);
        while let Some(node) = current {
            if !visited.insert(node.pid) {
                return false;
            }
            if node.pid == self.root || self.observed.contains_key(&node.pid) {
                return true;
            }
            let Some(parent) = node.parent_pid.filter(|p| *p != 0) else {
                return false;
            };
            if parent == self.root || self.observed.contains_key(&parent) {
                return true;
            }
            current = by_pid.get(&parent).copied();
        }
        false
    }

    pub fn scan(&mut self, processes: &[ProcessNode]) -> Scan {
        if let Some(context) = self.linux.clone() {
            return self.scan_linux(processes, &context);
        }
        let by_pid: HashMap<u32, &ProcessNode> = processes.iter().map(|p| (p.pid, p)).collect();
        let inside = |file: &Path| paths::contained(&self.install_path, file, false);
        let mut complete = !processes.iter().any(|p| {
            p.parent_pid.is_none()
                && p.pid != self.root
                && !self.observed.contains_key(&p.pid)
                && p.exe.as_deref().is_some_and(|e| inside(Path::new(e)))
        });
        let mut found: Vec<PathBuf> = Vec::new();
        let descendants: Vec<&ProcessNode> = processes
            .iter()
            .filter(|p| self.descendant(p, &by_pid))
            .collect();
        for process in descendants {
            let Some(exe) = process
                .exe
                .as_deref()
                .filter(|e| Path::new(e).is_absolute())
            else {
                complete = false;
                continue;
            };
            let executable = match dunce::canonicalize(exe) {
                Ok(path) => path,
                Err(error) => {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        complete = false;
                    }
                    continue;
                }
            };
            if self
                .observed
                .get(&process.pid)
                .is_some_and(|observed| !paths::same(observed, &executable))
            {
                continue;
            }
            // Keep proven intermediary ancestry even when a wrapper lives
            // outside the installation; it may spawn the real game later.
            self.observed.insert(process.pid, executable.clone());
            if !inside(Path::new(exe)) || !inside(&executable) {
                complete = false;
                continue;
            }
            if !found.iter().any(|f| paths::same(f, &executable)) {
                found.push(executable);
            }
        }
        found.sort_by(|a, b| compare_epic_strings(&a.to_string_lossy(), &b.to_string_lossy()));
        Scan {
            complete,
            paths: found,
        }
    }

    fn scan_linux(&mut self, processes: &[ProcessNode], context: &LinuxProcessContext) -> Scan {
        let by_pid: HashMap<u32, &ProcessNode> = processes.iter().map(|p| (p.pid, p)).collect();
        let prefix = paths::normalize(&context.wine_prefix_path);
        let same_prefix = |value: &str| paths::normalize(Path::new(value)) == prefix;
        let foreign = |node: &ProcessNode| {
            node.invocation_id
                .as_deref()
                .is_some_and(|id| id != context.invocation_id)
                || node
                    .wine_prefix_path
                    .as_deref()
                    .is_some_and(|p| !same_prefix(p))
        };
        let known_non_writer = |canonical: &Path| {
            let name = canonical
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            (INFRASTRUCTURE_PE_NAMES.contains(&name.as_str())
                && paths::contained(&prefix.join("drive_c").join("windows"), canonical, false))
                || (OVERLAY_PE_NAMES.contains(&name.as_str())
                    && paths::contained(&prefix, canonical, false))
        };
        // token / identity evidence first, whatever the listing order
        for node in processes {
            if let (Some(start), Some(id), Some(p)) = (
                &node.start_time,
                &node.invocation_id,
                &node.wine_prefix_path,
            ) && *id == context.invocation_id
                && same_prefix(p)
            {
                self.linux_observed.insert(node.pid, start.clone());
            }
        }
        let root = self.root;
        let identity_matches = |observed: &HashMap<u32, String>, node: &ProcessNode| {
            node.start_time.as_ref().is_some_and(|start| {
                observed.get(&node.pid) == Some(start)
                    || (node.pid == root && context.root_start_time.as_ref() == Some(start))
            })
        };
        let captured_ancestor = |observed: &HashMap<u32, String>, node: &ProcessNode| {
            let mut visited = std::collections::HashSet::new();
            let mut current = Some(node);
            while let Some(n) = current {
                if !visited.insert(n.pid) || foreign(n) {
                    return false;
                }
                if identity_matches(observed, n) {
                    return true;
                }
                current = n.parent_pid.and_then(|p| by_pid.get(&p).copied());
            }
            false
        };
        let mut complete = true;
        let mut found: Vec<PathBuf> = Vec::new();
        for node in processes {
            // a foreign token or prefix can't become ours through a reused pid
            if foreign(node) {
                continue;
            }
            let attributed = node.invocation_id.as_deref() == Some(context.invocation_id.as_str())
                || captured_ancestor(&self.linux_observed, node);
            if !attributed {
                // a helper that lost its token proves nothing, but an unknown
                // Windows process in the prefix may still write saves
                let in_prefix = node.invocation_id.is_none()
                    && node.wine_prefix_path.as_deref().is_some_and(same_prefix);
                if in_prefix {
                    if node.inspection_complete != Some(true) {
                        complete = false;
                    } else if let Some(pe) = &node.pe_executable_path
                        && !dunce::canonicalize(pe).is_ok_and(|c| known_non_writer(&c))
                    {
                        complete = false;
                    }
                }
                continue;
            }
            let (Some(start), Some(true), Some(_)) = (
                &node.start_time,
                node.inspection_complete,
                &node.wine_prefix_path,
            ) else {
                complete = false;
                continue;
            };
            self.linux_observed.insert(node.pid, start.clone());
            // Python, runtime wrappers and native overlays don't write saves
            let Some(pe) = &node.pe_executable_path else {
                continue;
            };
            let Ok(canonical) = dunce::canonicalize(pe) else {
                complete = false;
                continue;
            };
            if !paths::contained(&self.install_path, Path::new(pe), false)
                || !paths::contained(&self.install_path, &canonical, false)
            {
                // Wine's services and overlays can outlive the game
                if !known_non_writer(&canonical) {
                    complete = false;
                }
                continue;
            }
            if !found.contains(&canonical) {
                found.push(canonical);
            }
        }
        // live wrappers keep their identity (a later child inherits it); gone
        // pids never parent a future process
        self.linux_observed.retain(|pid, start| {
            by_pid
                .get(pid)
                .is_some_and(|n| n.start_time.as_ref() == Some(start))
        });
        found.sort_by(|a, b| compare_epic_strings(&a.to_string_lossy(), &b.to_string_lossy()));
        Scan {
            complete,
            paths: found,
        }
    }
}

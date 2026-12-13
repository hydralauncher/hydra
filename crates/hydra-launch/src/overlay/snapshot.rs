use std::collections::HashMap;
use std::path::PathBuf;

use sysinfo::{
    Process as SystemProcess, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind,
};

use super::evidence::{Evidence, Inspector};
use super::model::{ProcessId, normalize};

const CHILD_PROCESS_FLAG: &str = "--type=";

pub(crate) struct Process {
    pub(crate) id: ProcessId,
    pub(crate) exe: Option<PathBuf>,
    pub(crate) name: String,
    pub(crate) app_id: Option<String>,
    pub(crate) prefix: Option<PathBuf>,
    pub(crate) child_process: bool,
}

#[derive(Default)]
pub(crate) struct Snapshot {
    processes: HashMap<u32, Process>,
}

impl Snapshot {
    pub(crate) fn get(&self, pid: u32) -> Option<&Process> {
        self.processes.get(&pid)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Process> {
        self.processes.values()
    }

    pub(crate) fn contains(&self, pid: u32) -> bool {
        self.processes.contains_key(&pid)
    }
}

pub(crate) struct Scanner {
    system: Option<System>,
    warned: bool,
    inspector: Inspector,
}

impl Scanner {
    pub(crate) fn new() -> Self {
        let (system, warned) = match System::new() {
            Ok(system) => (Some(system), false),
            Err(error) => {
                log::warn!("sysinfo unavailable: {error}");
                (None, true)
            }
        };
        Self {
            system,
            warned,
            inspector: Inspector::new(),
        }
    }

    pub(crate) fn scan(&mut self) -> Snapshot {
        let system = match &mut self.system {
            Some(system) => system,
            None => match System::new() {
                Ok(system) => {
                    self.warned = false;
                    self.system.insert(system)
                }
                Err(error) => {
                    if !self.warned {
                        log::warn!("sysinfo unavailable: {error}");
                        self.warned = true;
                    }
                    return Snapshot::default();
                }
            },
        };
        let kind = ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cmd(UpdateKind::OnlyIfNotSet);
        let kind = if cfg!(target_os = "linux") {
            kind.with_cwd(UpdateKind::OnlyIfNotSet)
        } else {
            kind.with_environ(UpdateKind::OnlyIfNotSet)
        };
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let mut processes = HashMap::new();
        let mut alive = Vec::new();
        for process in system.processes().values() {
            let id = ProcessId {
                pid: process.pid().as_u32(),
                start_time: process.start_time(),
            };
            alive.push(id);
            let Evidence {
                app_id,
                prefix,
                executable,
            } = self.inspector.evidence(id, process);
            processes.insert(id.pid, entry(id, process, app_id, prefix, executable));
        }
        self.inspector.retain(&alive);
        Snapshot { processes }
    }
}

fn entry(
    id: ProcessId,
    process: &SystemProcess,
    app_id: Option<String>,
    prefix: Option<PathBuf>,
    executable: Option<PathBuf>,
) -> Process {
    Process {
        id,
        exe: executable
            .or_else(|| process.exe().map(PathBuf::from))
            .map(|path| normalize(&path)),
        name: process.name().to_string_lossy().into_owned(),
        app_id,
        prefix: prefix.map(|path| normalize(&path)),
        child_process: process
            .cmd()
            .iter()
            .any(|argument| argument.to_string_lossy().starts_with(CHILD_PROCESS_FLAG)),
    }
}

pub(crate) fn process_id(pid: u32) -> Option<ProcessId> {
    let mut system = System::new().ok()?;
    let id = sysinfo::Pid::from_u32(pid);
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing(),
    );
    let start_time = system.process(id)?.start_time();
    (start_time != 0).then_some(ProcessId { pid, start_time })
}

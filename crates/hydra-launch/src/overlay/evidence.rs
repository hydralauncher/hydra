use std::path::PathBuf;

use sysinfo::Process as SystemProcess;

use super::model::ProcessId;

#[derive(Clone, Default)]
pub(crate) struct Evidence {
    pub(crate) app_id: Option<String>,
    pub(crate) prefix: Option<PathBuf>,
    pub(crate) executable: Option<PathBuf>,
}

#[cfg(not(target_os = "linux"))]
pub(crate) struct Inspector;

#[cfg(not(target_os = "linux"))]
impl Inspector {
    pub(crate) fn new() -> Self {
        Self
    }

    pub(crate) fn evidence(&mut self, _id: ProcessId, process: &SystemProcess) -> Evidence {
        const APP_ID_VARIABLE: &str = "SteamAppId=";
        Evidence {
            app_id: process.environ().iter().find_map(|line| {
                line.to_str()?
                    .strip_prefix(APP_ID_VARIABLE)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
            }),
            ..Evidence::default()
        }
    }

    pub(crate) fn retain(&mut self, _alive: &[ProcessId]) {}
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use hydra_capture::linux_process::inspect_process;
    use hydra_overlay_host::protocol::ENV_STEAM_APP_ID;

    use super::{Evidence, ProcessId, SystemProcess};

    const INCOMPLETE_RETRY: Duration = Duration::from_secs(5);

    struct Cached {
        evidence: Evidence,
        retry_at: Option<Instant>,
    }

    pub(crate) struct Inspector {
        cache: HashMap<ProcessId, Cached>,
    }

    impl Inspector {
        pub(crate) fn new() -> Self {
            Self {
                cache: HashMap::new(),
            }
        }

        pub(crate) fn evidence(&mut self, id: ProcessId, process: &SystemProcess) -> Evidence {
            let now = Instant::now();
            if let Some(cached) = self.cache.get(&id)
                && cached.retry_at.is_none_or(|at| now < at)
            {
                return cached.evidence.clone();
            }
            let name = process.name().to_string_lossy();
            let inspection = inspect_process(id.pid, process.exe(), &name, process.cwd());
            let evidence = Evidence {
                app_id: inspection
                    .environment
                    .get(ENV_STEAM_APP_ID)
                    .filter(|value| !value.is_empty())
                    .cloned(),
                prefix: inspection.wine_prefix_path.map(Into::into),
                executable: inspection
                    .pe_executable_path
                    .or_else(|| {
                        inspection
                            .environment
                            .get("APPIMAGE")
                            .filter(|value| !value.is_empty())
                            .cloned()
                    })
                    .map(Into::into),
            };
            self.cache.insert(
                id,
                Cached {
                    evidence: evidence.clone(),
                    retry_at: (!inspection.complete).then_some(now + INCOMPLETE_RETRY),
                },
            );
            evidence
        }

        pub(crate) fn retain(&mut self, alive: &[ProcessId]) {
            self.cache.retain(|id, _| alive.contains(id));
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) use linux::Inspector;

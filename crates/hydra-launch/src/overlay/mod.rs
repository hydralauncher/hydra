use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use hydra_overlay_host::protocol::{ENV_DISABLE, ENV_ENABLE, ENV_SESSION};
use serde_json::{Map, Value};

use crate::{anticheat, is_windows_executable};

#[cfg(windows)]
mod browser;
mod clock;
mod evidence;
#[cfg(windows)]
mod injector;
mod membership;
mod model;
mod persist;
#[cfg(windows)]
mod policy;
mod registry;
mod snapshot;
#[cfg(target_os = "linux")]
pub mod steam_options;
mod supervisor;

pub use clock::tick_ms;
pub use hydra_overlay_host::protocol::{
    Api, Placement, RELEASE, SlotSnapshot, evidence as queue_evidence, hooks, reason,
};
pub use model::Phase as SessionPhase;
pub use registry::{
    InjectionStatus, MemberStatus, SessionHandle, SessionStatus, on_sessions_change, sessions,
};
pub use status_text::reason_text;
mod status_text;

pub fn enabled_for(game: Option<&Map<String, Value>>) -> bool {
    let Some(game) = game else {
        return true;
    };
    match game.get("overlayEnabled").and_then(Value::as_bool) {
        Some(enabled) => enabled,
        None => !from_store_launcher(game),
    }
}

fn from_store_launcher(game: &Map<String, Value>) -> bool {
    let text = |key: &str| game.get(key).and_then(Value::as_str);
    let flag = |key: &str| game.get(key).and_then(Value::as_bool) == Some(true);
    text("shop") == Some("epic")
        || matches!(text("source"), Some("steam" | "epic"))
        || flag("hasActiveSteamImport")
        || flag("hasActiveEpicImport")
        || text("executablePath").is_some_and(in_steam_library)
}

fn in_steam_library(path: &str) -> bool {
    path.to_ascii_lowercase()
        .replace('\\', "/")
        .contains("/steamapps/common/")
}

pub fn wanted(
    key: &str,
    executable: &str,
    game: Option<&Map<String, Value>>,
    detection: &Option<(std::path::PathBuf, Vec<std::path::PathBuf>)>,
) -> bool {
    if (cfg!(windows) && !is_windows_executable(executable)) || !enabled_for(game) {
        return false;
    }
    let Some((resolved, roots)) = detection else {
        log::info!("Overlay skipped for {key}: executable could not be verified");
        return false;
    };
    match anticheat::detect(resolved, roots) {
        Some(product) => {
            log::info!("Overlay skipped for {key}: {product} found in the install folder");
            false
        }
        None => true,
    }
}

pub fn detection_roots(
    executable: &str,
    game: Option<&Map<String, Value>>,
    download: Option<&Map<String, Value>>,
    steam_install: Option<&Path>,
) -> Option<(std::path::PathBuf, Vec<std::path::PathBuf>)> {
    let exe = Path::new(executable).canonicalize().ok()?;
    let mut roots = Vec::new();
    let mut add = |candidate: &Path| {
        let Ok(root) = candidate.canonicalize() else {
            return;
        };
        if model::dedicated_root(&root) && exe.starts_with(&root) && !roots.contains(&root) {
            roots.push(root);
        }
    };
    if let Some(root) = steam_install {
        add(root);
    }
    for record in [download, game].into_iter().flatten() {
        let Some(path) = record.get("downloadPath").and_then(Value::as_str) else {
            continue;
        };
        let Some(folder) = record.get("folderName").and_then(Value::as_str) else {
            continue;
        };
        let mut parts = Path::new(folder).components();
        if !matches!(parts.next(), Some(std::path::Component::Normal(_))) || parts.next().is_some()
        {
            continue;
        }
        add(&Path::new(path).join(folder));
    }
    Some((exe, roots))
}

pub fn disabled_environment() -> [(&'static str, &'static str); 1] {
    [(ENV_DISABLE, "1")]
}

const PRELOAD_VARIABLE: &str = "LD_PRELOAD";

pub(crate) fn preload_environment(
    library: Option<String>,
    launch: &BTreeMap<String, String>,
) -> Option<(&'static str, String)> {
    let library = library?;
    let listed = launch
        .get(PRELOAD_VARIABLE)
        .cloned()
        .or_else(|| std::env::var(PRELOAD_VARIABLE).ok())
        .filter(|listed| !listed.is_empty());
    let value = match listed {
        Some(listed) => format!("{listed}:{library}"),
        None => library,
    };
    Some((PRELOAD_VARIABLE, value))
}

pub fn launch_environment(overlay: Option<&Prepared>) -> Vec<(String, String)> {
    overlay.map(Prepared::environment).unwrap_or_else(|| {
        disabled_environment()
            .into_iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect()
    })
}

pub fn configure(
    command: &mut Command,
    overlay: Option<&Prepared>,
    launch: &BTreeMap<String, String>,
) {
    command.envs(launch_environment(overlay));
    command.envs(launch).envs(preload_environment(
        overlay.and_then(Prepared::preload),
        launch,
    ));
}

pub struct Prepared {
    key: String,
    id: String,
    handle: std::sync::Arc<registry::SessionHandle>,
    anchor: model::Anchor,
    lease: u64,
    committed: bool,
    #[cfg(windows)]
    early: std::sync::Mutex<Option<(hydra_overlay_host::Ticket, bool)>>,
}

pub fn begin(
    key: &str,
    executable: &str,
    game: Option<&Map<String, Value>>,
    download: Option<&Map<String, Value>>,
    steam_install: Option<&Path>,
    app_id: Option<&str>,
    compat_prefix: Option<&Path>,
) -> Option<Prepared> {
    if hydra_core::test_mode::block("overlay session (hydra-launch)") {
        return None;
    }
    let anchor = model::Anchor::from_game(
        executable,
        game,
        download,
        steam_install,
        app_id,
        compat_prefix,
    );
    prepare(key, anchor)
}

pub fn begin_shared(
    key: &str,
    executable: &str,
    game: Option<&Map<String, Value>>,
    install: Option<&Path>,
    companions: &[std::path::PathBuf],
    compat_prefix: Option<&Path>,
) -> Option<Prepared> {
    if hydra_core::test_mode::block("overlay session (hydra-emulators)") {
        return None;
    }
    let roots = detection_roots(executable, game, None, install);
    if !wanted(key, executable, game, &roots) {
        return None;
    }
    let since = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    prepare(
        key,
        model::Anchor::shared(executable, install, companions, compat_prefix, since),
    )
}

/// macOS has no overlay library to load into a game.
const AVAILABLE: bool = cfg!(not(target_os = "macos"));

fn prepare(key: &str, anchor: model::Anchor) -> Option<Prepared> {
    if !AVAILABLE {
        return None;
    }
    let (lease, handle) = supervisor::prepare(key, anchor.clone())?;
    let id = String::from_utf8_lossy(&handle.id().hex()).into_owned();
    Some(Prepared {
        key: key.to_string(),
        id,
        handle,
        anchor,
        lease,
        committed: false,
        #[cfg(windows)]
        early: std::sync::Mutex::new(None),
    })
}

impl Prepared {
    pub fn environment(&self) -> Vec<(String, String)> {
        vec![
            (ENV_ENABLE.to_string(), "1".to_string()),
            (ENV_SESSION.to_string(), self.id.clone()),
        ]
    }
    #[cfg(target_os = "linux")]
    pub fn preload(&self) -> Option<String> {
        match hydra_overlay_host::gl_preload() {
            Ok(library) => Some(library.to_string_lossy().into_owned()),
            Err(error) => {
                log::warn!("OpenGL overlay skipped for {}: {error}", self.key);
                None
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    pub fn preload(&self) -> Option<String> {
        None
    }
    pub fn started(mut self, pid: Option<u32>) {
        supervisor::send(supervisor::Command::Track {
            lease: self.lease,
            handle: self.handle.clone(),
            anchor: self.anchor.clone(),
            root: pid.and_then(snapshot::process_id),
            #[cfg(windows)]
            early: self.early.lock().unwrap_or_else(|e| e.into_inner()).take(),
        });
        self.committed = true;
    }
    pub fn spawn_early(&self, command: Command) -> Option<u32> {
        #[cfg(windows)]
        {
            spawn_early(self, command)
        }
        #[cfg(not(windows))]
        {
            let _ = command;
            None
        }
    }
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if !self.committed {
            supervisor::send(supervisor::Command::Abort(self.lease));
        }
    }
}

#[cfg(windows)]
fn spawn_early(prepared: &Prepared, command: Command) -> Option<u32> {
    let key = &prepared.key;
    use hydra_overlay_host::{OffsetTable, SuspendedChild, Ticket};

    let handle = &prepared.handle;
    let library = match injector::X64.staged() {
        Ok(library) => library,
        Err(error) => {
            log::warn!("Overlay early injection skipped for {key}: {error}");
            return None;
        }
    };
    let child = match SuspendedChild::spawn(command) {
        Ok(child) => child,
        Err(error) => {
            log::info!("Overlay early injection skipped for {key}: {error}");
            return None;
        }
    };
    let pid = child.pid();
    let ticket = Ticket::publish(pid, handle.id(), &OffsetTable::shared()).ok();
    let queued = ticket.is_some()
        && child
            .queue_load(&library)
            .map_err(|error| log::info!("Overlay early injection of {key} failed: {error}"))
            .is_ok();
    drop(child.resume());
    *prepared.early.lock().unwrap_or_else(|e| e.into_inner()) =
        ticket.map(|ticket| (ticket, queued));
    Some(pid)
}

pub fn restore(db: std::sync::Arc<hydra_db::Db>) {
    if !AVAILABLE {
        return;
    }
    if hydra_core::test_mode::block("overlay restore (hydra-launch)") {
        return;
    }
    supervisor::send(supervisor::Command::Restore(db));
}

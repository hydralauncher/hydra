//! Managed Epic on Linux in the app: the real `Host` of
//! `hydra_epic::linux_runtime` (the supervised umu-run, `python-runner`
//! next to Legendary, `epic-prerequisite-runner.exe` in the resources, the
//! Wine prefix paths, the `/proc` prefix scan, the supervised umu runs),
//! the Linux part of a managed launch (its preparation, the game's start,
//! the release of its resources) and the managed winetricks button.
//!
//! `HYDRA_EPIC_DRY_RUN=1` refuses every umu run here (the probe, the
//! prerequisites, path mapping, the game, winetricks) with a logged
//! `epic-dry-run` failure, so tests never download a runtime or start a
//! game.
//!
//! `HYDRA_DEV_EPIC_LINUX_PROBE=<install folder>` prepares the runtime once
//! for a fixture artifact (no Epic account, link or game: umu's runtime
//! download and the `--probe` run, then the receipt), logs the result and
//! quits the app. Only its own runs pass the dry run.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use hydra_db::keys;
use hydra_epic::cloud_saves::{SaveSession, game_choices};
use hydra_epic::launch::{LaunchParameters, LinuxProcessContext};
use hydra_epic::linux::{Context, OwnershipToken};
use hydra_epic::linux_runtime::{
    GameLaunch, Host, Lease, LinuxRuntime, Preparation, RuntimeTarget, Status, StatusListener,
    SupervisedUmu, Tool, supervised_umu,
};
use hydra_epic::runtime::DRY_RUN_ERROR;
use hydra_epic::{Cancel, EpicError, legendary, paths, supervised};
use hydra_launch::launcher_status::{self, UmuStatus};
use hydra_launch::wine;
use serde_json::{Map, Value};

use super::epic_managed::{self, Managed};

static RUNTIME: OnceLock<Arc<LinuxRuntime>> = OnceLock::new();
/// The dev probe is running (its umu runs pass the dry run).
static DEV_PROBE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The Linux compatibility runtime (built with the managed services, Linux
/// only).
pub fn runtime() -> Option<&'static Arc<LinuxRuntime>> {
    RUNTIME.get()
}

fn dry_run() -> bool {
    hydra_epic::runtime::dry_run()
}

fn preferences() -> Option<Map<String, Value>> {
    epic_managed::db().get(keys::USER_PREFERENCES)
}

/// `<resources>/epic/epic-prerequisite-runner.exe` in a package, else
/// `binaries/epic-prerequisite-runner/x64/`
/// (tools/package/build-epic-prerequisite-runner.sh).
pub(crate) fn prerequisite_helper() -> PathBuf {
    const NAME: &str = "epic-prerequisite-runner.exe";
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    if let Some(dir) = exe_dir.as_ref() {
        for candidate in [
            dir.join("epic").join(NAME),
            dir.join("resources").join("epic").join(NAME),
        ] {
            if candidate.is_file() {
                return candidate;
            }
        }
        if let Some(found) = dir
            .ancestors()
            .map(|d| {
                d.join("binaries")
                    .join("epic-prerequisite-runner")
                    .join("x64")
                    .join(NAME)
            })
            .find(|p| p.is_file())
        {
            return found;
        }
    }
    PathBuf::from("binaries/epic-prerequisite-runner/x64").join(NAME)
}

/// What the Linux runtime needs from the rest of the app.
struct AppHost {
    user_data: PathBuf,
    /// The managed umu versions whose fallback was already logged.
    fallbacks: Mutex<HashSet<String>>,
}

impl Host for AppHost {
    fn user_data(&self) -> PathBuf {
        self.user_data.clone()
    }

    fn python_runner(&self) -> Option<PathBuf> {
        legendary::linux_python_runner().ok()
    }

    /// The umu-run for supervised runs (a fallback from a managed version to
    /// the bundled one is logged once per version).
    fn supervised_umu(&self) -> SupervisedUmu {
        let managed = hydra_launch::umu_updater::managed_binary();
        let umu = supervised_umu(managed.as_deref(), hydra_launch::umu::bundled_binary());
        if let Some(managed) = managed.filter(|m| *m != umu.binary) {
            let version = managed
                .parent()
                .and_then(Path::file_name)
                .map(|v| v.to_string_lossy().into_owned())
                .unwrap_or_default();
            if self
                .fallbacks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(version)
            {
                log::info!(
                    "[epic] using the bundled umu-run {} for managed integrations (protocol not validated)",
                    umu.version
                );
            }
        }
        umu
    }

    fn prerequisite_helper(&self) -> PathBuf {
        prerequisite_helper()
    }

    /// The preferences' defaultWinePrefixPath, else the default prefix root
    fn default_prefix_root(&self) -> Option<PathBuf> {
        wine::default_root(&wine::Roots::current()?, preferences().as_ref())
    }

    fn default_proton_path(&self) -> Option<PathBuf> {
        preferences()?
            .get("defaultProtonPath")
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
    }

    fn resolve_prefix(&self, path: &Path) -> Option<PathBuf> {
        Some(wine::resolve_prefix_path(
            &path.to_string_lossy(),
            &wine::home(),
        ))
    }

    fn valid_proton(&self, path: &Path) -> bool {
        hydra_launch::umu::is_valid_proton_path(path)
    }

    fn prefix_busy(&self, prefix: &Path) -> bool {
        supervised::has_prefix_processes(prefix)
    }

    fn spawn(&self, options: supervised::Options) -> hydra_epic::error::Result<Arc<dyn Tool>> {
        if dry_run() && !DEV_PROBE.load(std::sync::atomic::Ordering::SeqCst) {
            let what = options.args.get(1).map_or("", String::as_str);
            let what = Path::new(what)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            eprintln!("[epic] dry run: skipped umu-run {what}");
            return Err(EpicError::new(DRY_RUN_ERROR));
        }
        Ok(Arc::new(supervised::spawn(options)?))
    }
}

/// Built with the managed services (Linux x64 only); the cloud saves then
/// work inside the games' prefixes.
pub(crate) fn build(user_data: &Path, managed: &Managed) {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) || RUNTIME.get().is_some() {
        return;
    }
    let runtime = Arc::new(LinuxRuntime::new(Arc::new(AppHost {
        user_data: user_data.to_path_buf(),
        fallbacks: Mutex::default(),
    })));
    managed.saves.set_linux_runtime(runtime.clone());
    let _ = RUNTIME.set(runtime.clone());
    dev_probe(runtime);
}

/// `HYDRA_DEV_EPIC_LINUX_PROBE`: see the module comment.
fn dev_probe(runtime: Arc<LinuxRuntime>) {
    let Some(install) = std::env::var_os("HYDRA_DEV_EPIC_LINUX_PROBE").filter(|v| !v.is_empty())
    else {
        return;
    };
    DEV_PROBE.store(true, std::sync::atomic::Ordering::SeqCst);
    std::thread::spawn(move || {
        let target = RuntimeTarget {
            owner: hydra_epic::managed::Owner {
                environment: "dev".into(),
                user_id: "probe".into(),
                epic_account_id: "probe".into(),
            },
            artifact_id: "HydraProbe".into(),
            platform: "Windows".into(),
        };
        let started = std::time::Instant::now();
        eprintln!(
            "[epic] dev probe: preparing the runtime for {}",
            PathBuf::from(&install).display()
        );
        let result = runtime.prepare(
            &hydra_epic::linux_runtime::GameChoices::default(),
            &target,
            &Preparation {
                cancel: Cancel::new(),
                offline: false,
                build_version: Some("probe".into()),
                install_path: PathBuf::from(install),
                on_status: Some(Arc::new(|status| {
                    eprintln!("[epic] dev probe status: {status:?}")
                })),
            },
        );
        eprintln!(
            "[epic] dev probe finished in {:.1} s: {result:#?}",
            started.elapsed().as_secs_f64()
        );
        DEV_PROBE.store(false, std::sync::atomic::Ordering::SeqCst);
        crate::ui_thread::invoke(|cx| cx.quit());
    });
}

fn code(error: EpicError) -> String {
    error.0
}

fn game(object_id: &str) -> Option<Map<String, Value>> {
    epic_managed::db().get_in(keys::GAMES, &keys::game("epic", object_id))
}

fn runtime_target(session: &SaveSession) -> RuntimeTarget {
    RuntimeTarget {
        owner: session.target.owner.clone(),
        artifact_id: session.target.artifact_id.clone(),
        platform: session.target.platform.clone(),
    }
}

/// The runtime's umu statuses, reported to the game's launcher window.
fn status_reporter(key: &str) -> StatusListener {
    let key = key.to_string();
    Arc::new(move |status| {
        launcher_status::report_umu(
            &key,
            match status {
                Status::Progress(message) => UmuStatus::Progress(message),
                Status::Ready => UmuStatus::Ready,
                Status::Failed(message) => UmuStatus::Failed(message),
            },
        )
    })
}

// ---- a launch's resources --------------------------------------------------

/// The prepared prefix, its lease and the ownership token of one launch,
/// held until the game's tree is gone and its saves settled.
pub struct Resources {
    pub context: Context,
    lease: Lease,
    token: Mutex<Option<OwnershipToken>>,
    handle: Mutex<Option<Arc<dyn Tool>>>,
    pub cancel: Cancel,
    released: Mutex<bool>,
}

impl Resources {
    pub fn handle(&self) -> Option<Arc<dyn Tool>> {
        self.handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_handle(&self, handle: &Arc<dyn Tool>) {
        *self.handle.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle.clone());
    }

    /// The watcher's evidence of this launch.
    pub fn process_context(&self, handle: &Arc<dyn Tool>) -> LinuxProcessContext {
        LinuxProcessContext {
            invocation_id: handle.invocation_id(),
            wine_prefix_path: self.context.wine_prefix_path.clone(),
            root_start_time: handle.root_start_time(),
        }
    }

    /// What started is stopped (always with `terminate`, else when nothing
    /// spawned or the launch was cancelled), the retained cleanups retried,
    /// the token removed and the prefix freed. A tree that won't stop keeps
    /// the lease and the token (`cleanup-failed`).
    pub fn release(&self, terminate: bool) -> Result<(), String> {
        let mut released = self.released.lock().unwrap_or_else(|e| e.into_inner());
        if *released {
            return Ok(());
        }
        let handle = self.handle();
        if terminate || handle.is_none() {
            self.cancel.cancel();
        }
        let failed = || "cleanup-failed".to_string();
        if (terminate || self.cancel.is_cancelled())
            && let Some(handle) = handle
        {
            handle.terminate().map_err(|_| failed())?;
        }
        if let Some(runtime) = runtime() {
            runtime
                .retry_cleanups(Some(&self.context.wine_prefix_path))
                .map_err(|_| failed())?;
        }
        if let Some(token) = self.token.lock().unwrap_or_else(|e| e.into_inner()).take() {
            token.dispose();
        }
        self.lease.release();
        *released = true;
        Ok(())
    }
}

/// A launch's Linux preparation: the runtime and the build's prerequisites
/// in the prefix (statuses to the game launcher window), the prefix's
/// session lease, the save session captured again inside the prefix (the
/// preparation may have made it), and the ownership token mapped into it.
pub fn prepare(
    managed: &Managed,
    key: &str,
    object_id: &str,
    session: &Arc<SaveSession>,
    offline: bool,
    cancel: &Cancel,
) -> Result<(Arc<SaveSession>, Arc<Resources>), String> {
    let runtime = runtime().ok_or("compatibility-runtime-unavailable")?;
    let game = game(object_id).ok_or("installation-missing")?;
    let target = runtime_target(session);
    let context = runtime
        .ensure_prerequisites(
            &game_choices(&game),
            &target,
            &session.installed,
            cancel,
            offline,
            Some(status_reporter(key)),
        )
        .map_err(code)?;
    if session.installed.prereq_info().is_some() {
        managed
            .installation
            .confirm_prerequisites(&session.target, &session.installed, cancel)
            .map_err(code)?;
    }
    let lease = runtime.acquire_session(&context, cancel).map_err(code)?;
    let resources = Arc::new(Resources {
        context,
        lease,
        token: Mutex::new(None),
        handle: Mutex::new(None),
        cancel: cancel.clone(),
        released: Mutex::new(false),
    });
    let prepared = (|| {
        let session = managed
            .saves
            .capture_in_prefix(
                object_id,
                cancel,
                Some(&resources.context.wine_prefix_path),
                offline,
            )
            .map_err(code)?;
        session.set_linux_prefix_lease(&resources.lease.id);
        let token = OwnershipToken::prepare(
            &managed.runtime.workspace(&session.target),
            object_id,
            session.installed.requires_ot() && !offline,
            |directory| runtime.map_path(&resources.context, directory, cancel),
        )
        .map_err(code)?;
        *resources.token.lock().unwrap_or_else(|e| e.into_inner()) = Some(token);
        Ok::<_, String>(session)
    })();
    match prepared {
        Ok(session) => Ok((session, resources)),
        Err(error) => {
            let _ = resources.release(false);
            Err(error)
        }
    }
}

/// The parameters inside the prefix: the executable and working folder
/// found again in the install (Windows paths without case), the ownership
/// token's `-epicovt=` translated.
pub fn translate(
    resources: &Resources,
    session: &SaveSession,
    parameters: LaunchParameters,
) -> Result<LaunchParameters, String> {
    let install = &session.installed.install_path;
    let relative = |path: &Path| {
        path.strip_prefix(install)
            .map(|r| r.to_string_lossy().replace('/', "\\"))
            .map_err(|_| "invalid-path".to_string())
    };
    let executable = paths::resolve_windows_path(install, &relative(&parameters.executable)?)
        .ok()
        .flatten()
        .ok_or("invalid-path")?;
    let working_directory = if paths::same(&parameters.working_directory, install) {
        install.clone()
    } else {
        paths::resolve_windows_path(install, &relative(&parameters.working_directory)?)
            .ok()
            .flatten()
            .ok_or("invalid-path")?
    };
    let token = resources.token.lock().unwrap_or_else(|e| e.into_inner());
    let token = token.as_ref().ok_or("invalid-path")?;
    token
        .translate(LaunchParameters {
            executable,
            working_directory,
            ..parameters
        })
        .map_err(code)
}

/// The game's start: `<python-runner> <umu-run> <game.exe> <Epic args>
/// [launch options]` (gamemoderun in front when asked) in the prepared
/// prefix; `on_spawn` records the process proof at once.
#[allow(clippy::too_many_arguments)]
pub fn launch(
    resources: &Arc<Resources>,
    key: &str,
    parameters: &LaunchParameters,
    launch_options: Option<&str>,
    use_gamemode: bool,
    use_mangohud: bool,
    on_spawn: impl FnOnce(&Arc<dyn Tool>),
    was_game_detected: Arc<dyn Fn() -> bool + Send + Sync>,
) -> Result<Arc<dyn Tool>, String> {
    if resources.cancel.is_cancelled() {
        return Err("operation-cancelled".into());
    }
    let runtime = runtime().ok_or("compatibility-runtime-unavailable")?;
    let context = &resources.context;
    let mut base_args = vec![
        context.umu_binary_path.to_string_lossy().into_owned(),
        parameters.executable.to_string_lossy().into_owned(),
    ];
    base_args.extend(parameters.args.iter().cloned());
    let wrappers: Vec<String> = if use_gamemode {
        vec!["gamemoderun".into()]
    } else {
        Vec::new()
    };
    let resolved = hydra_launch::args::resolve_launch_command(
        &context.python_runner_path.to_string_lossy(),
        &base_args,
        launch_options,
        &wrappers,
    );
    let launch = GameLaunch {
        command: PathBuf::from(&resolved.command),
        args: resolved.args,
        working_directory: parameters.working_directory.clone(),
        epic_environment: parameters.environment.clone(),
        options_environment: resolved.env.into_iter().collect(),
        launch_options: hydra_launch::args::parse_launch_options(launch_options),
        mangohud: use_mangohud,
        cancel: resources.cancel.clone(),
        on_status: Some(status_reporter(key)),
        was_game_detected,
    };
    let handle = runtime
        .launch_game(context, &resources.lease, launch, |handle| {
            resources.set_handle(handle);
            on_spawn(handle);
        })
        .map_err(code)?;
    resources.set_handle(&handle);
    if resources.cancel.is_cancelled() {
        let _ = handle.terminate();
        return Err("operation-cancelled".into());
    }
    // the power save blocker learns of the compatibility launch
    hydra_launch::power_save::mark_compatibility_launch_started(key);
    Ok(handle)
}

/// Retries the cleanup of every prefix with retained trees.
pub fn retry_cleanups() -> Result<(), String> {
    match runtime() {
        Some(runtime) => runtime.retry_cleanups(None).map_err(code),
        None => Ok(()),
    }
}

// ---- the Compatibility tab and startup ---------------------------------------

/// What a managed Epic install actually runs with.
#[derive(Clone, Debug, PartialEq)]
pub struct GameCompatibility {
    pub wine_prefix_path: String,
    pub proton_name: String,
    /// "game" | "global" | "umu"
    pub proton_source: &'static str,
}

/// A managed Epic install's prefix and Proton, read without preparing or
/// downloading anything, for an import of the signed-in account; None
/// otherwise (the tab shows the record's prefix).
pub fn game_compatibility(shop: &str, object_id: &str) -> Option<GameCompatibility> {
    if !cfg!(target_os = "linux") || shop != "epic" {
        return None;
    }
    let runtime = runtime()?;
    let game = game(object_id)?;
    let auth = super::epic::auth_context()?;
    let scope = game.get("epicImportScope").and_then(Value::as_object)?;
    let field = |key: &str| scope.get(key).and_then(Value::as_str);
    if game.get("isDeleted").and_then(Value::as_bool) == Some(true)
        || field("environment") != Some(auth.environment.as_str())
        || field("userId") != Some(auth.user_id.as_str())
    {
        return None;
    }
    // no installation: None
    let installation = game.get("epicInstallation").and_then(Value::as_object)?;
    let owner = hydra_epic::installation::parse_owner(installation.get("owner"))?;
    let artifact = installation.get("artifactId").and_then(Value::as_str)?;
    match runtime.compatibility(&game_choices(&game), &owner, artifact) {
        Ok((prefix, proton_name, proton_source)) => Some(GameCompatibility {
            wine_prefix_path: prefix.to_string_lossy().into_owned(),
            proton_name,
            proton_source,
        }),
        Err(error) => {
            log::warn!("[epic] Linux compatibility of {object_id}: {}", error.0);
            None
        }
    }
}

/// Once the integration started on Linux: stopped installs' leftover
/// ownership tokens go.
pub fn reconcile_ownership_tokens() {
    let Some(runtime) = runtime() else {
        return;
    };
    let games: Vec<Map<String, Value>> = epic_managed::db()
        .entries::<Map<String, Value>>(keys::GAMES)
        .map(|entries| entries.into_iter().map(|(_, game)| game).collect())
        .unwrap_or_default();
    let (removed, preserved) = runtime.reconcile_ownership_tokens(&games);
    if removed + preserved > 0 {
        log::info!("[epic] ownership tokens at startup: {removed} removed, {preserved} kept");
    }
}

// ---- winetricks --------------------------------------------------------------

/// `umu-run winetricks --gui` in the game's prepared prefix (offline:
/// nothing is downloaded), the prefix held until its whole tree exits.
/// Blocks: call it from a worker.
pub fn open_winetricks(object_id: &str) -> bool {
    match open_winetricks_inner(object_id) {
        Ok(()) => true,
        // a running or missing game, a busy prefix, a sign-in or no Epic
        // runtime: expected states, not failures
        Err(error)
            if matches!(
                error.as_str(),
                "game-running"
                    | "installation-missing"
                    | "unsupported-platform"
                    | "legendary-unavailable"
                    | "save-operation-active"
                    | "compatibility-prefix-busy"
                    | "hydra-auth-required"
                    | "session-expired"
                    | "different-account"
            ) =>
        {
            log::warn!("[epic] managed winetricks didn't open for {object_id}: {error}");
            false
        }
        Err(error) => {
            log::error!("[epic] managed winetricks didn't open for {object_id}: {error}");
            false
        }
    }
}

fn open_winetricks_inner(object_id: &str) -> Result<(), String> {
    let runtime = runtime().ok_or("unsupported-platform")?;
    let managed = epic_managed::managed().ok_or("legendary-unavailable")?;
    let key = keys::game("epic", object_id);
    let game = game(object_id).ok_or("installation-missing")?;
    let installed = game
        .get("epicInstallation")
        .is_some_and(|i| !i.is_null() && i != &Value::Bool(false));
    if game.get("isDeleted").and_then(Value::as_bool) == Some(true)
        || !installed
        || super::epic_launch::has_session(&key)
    {
        return Err("game-running".into());
    }
    let session = managed
        .saves
        .capture(object_id, &Cancel::new(), true)
        .map_err(code)?;
    let context = runtime
        .prepare(
            &game_choices(&game),
            &runtime_target(&session),
            &Preparation {
                cancel: Cancel::new(),
                offline: true,
                build_version: Some(session.installed.version.clone()),
                install_path: session.installed.install_path.clone(),
                on_status: None,
            },
        )
        .map_err(code)?;
    let lease = runtime
        .acquire_session(&context, &Cancel::new())
        .map_err(code)?;
    let opened = managed
        .saves
        .assert_session_current(&session)
        .and_then(|()| runtime.open_winetricks(&context));
    match opened {
        Ok(handle) => {
            let object_id = object_id.to_string();
            std::thread::spawn(move || {
                if handle.wait_tree_exit().is_err() && handle.terminate().is_err() {
                    // the tree keeps the prefix
                    log::warn!("[epic] compatibility tool cleanup remains pending for {object_id}");
                    return;
                }
                lease.release();
            });
            Ok(())
        }
        Err(error) => {
            lease.release();
            Err(code(error))
        }
    }
}

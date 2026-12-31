//! The auto-updater's app side: a check at startup and every 50 minutes,
//! the download when the app can install itself, the "update ready" OS and
//! local notifications once per run, the restart that installs the update,
//! and the install on quit. The title bar's update indicator is
//! `update_indicator.rs`. The feeds, the rollout, the verified download,
//! staging, the install and the rollback are `hydra-update`; this side adds
//! the preferences ("Get updates early", "Send anonymous update reports"),
//! the confirmation that the new build runs, and the reports to hydra-api.
//!
//! Updates aren't optional: a downloaded update installs on the next quit,
//! on the next start when that quit never got to it ([`install_on_start`]),
//! and while Hydra waits hidden in the tray, by a restart the user doesn't
//! see once nothing is going on ([`idle_restart`]).
//!
//! Dev hooks: `HYDRA_DEV_UPDATE_STATE=manual|downloading|ready|failed|flow`
//! shows the indicator without a feed; `HYDRA_DEV_UPDATE_RESTART=1` restarts as
//! soon as a real update is ready (to test the restart path unattended);
//! `HYDRA_DEV_UPDATE_IDLE_SECS=<n>` checks for the tray's idle restart every
//! n seconds, after n seconds in the tray.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Context, Entity, Global};
use hydra_update::stage::Staged;
use hydra_update::{Config, Target};

use crate::app;
use crate::notices::{Kind, Notice};
use crate::ui_thread;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    /// Up to date, still checking, or no feed: no indicator.
    Hidden,
    /// An update this copy can't install itself: the release page.
    Manual {
        version: String,
        page: Option<String>,
    },
    Downloading {
        version: String,
        /// 0..1
        progress: f32,
    },
    Ready {
        version: String,
    },
    Failed {
        version: String,
    },
}

pub struct AppUpdate {
    pub phase: Phase,
    /// When the phase last changed.
    pub changed_at: Instant,
}

impl AppUpdate {
    fn set(&mut self, phase: Phase, cx: &mut Context<Self>) {
        if phase == self.phase {
            return;
        }
        if std::mem::discriminant(&phase) != std::mem::discriminant(&self.phase) {
            self.changed_at = Instant::now();
        }
        self.phase = phase;
        cx.notify();
    }
}

struct UpdateGlobal(Entity<AppUpdate>);

impl Global for UpdateGlobal {}

pub fn entity(cx: &App) -> Option<Entity<AppUpdate>> {
    cx.try_global::<UpdateGlobal>().map(|g| g.0.clone())
}

fn set_phase(phase: Phase, cx: &mut App) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |u, cx| u.set(phase, cx));
    }
}

/// What the quit needs to install, filled once an update is staged.
struct Pending {
    updater_dir: PathBuf,
    staged: Staged,
    target: Target,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
/// A restart into the update was asked for; else a plain quit installs
/// without starting the app again.
static RESTART: AtomicBool = AtomicBool::new(false);
/// The restart happens while Hydra is in the tray: the new build starts
/// there too (`--hidden`).
static RESTART_HIDDEN: AtomicBool = AtomicBool::new(false);
/// The tray's idle restart is being watched for.
static IDLE_WATCH: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
/// The "update ready" notification shows once per run.
static NOTIFIED: AtomicBool = AtomicBool::new(false);

/// Set by [`on_start`], so quitting (after the app core is gone) still
/// finds it.
static UPDATER_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn updater_dir() -> PathBuf {
    UPDATER_DIR
        .get()
        .cloned()
        .unwrap_or_else(|| app::core().native_dir.join("updater"))
}

/// How long a new build runs before it counts as healthy.
const CONFIRM_AFTER: Duration = Duration::from_secs(60);

/// Right after the single-instance lock: counts this start against a
/// waiting install, which is rolled back once it failed too often. True
/// when the old build was started instead: exit at once.
pub fn on_start(user_data: &std::path::Path) -> bool {
    let current = hydra_core::config::app_version();
    let dir = UPDATER_DIR.get_or_init(|| user_data.join("updater"));
    if super::pr_builds::running().is_some() {
        return false;
    }
    hydra_update::health::on_start(dir, current) == hydra_update::health::Start::RolledBack
}

/// Right after [`on_start`], before any window: an update the last run
/// downloaded but never installed (its quit was forced, the system shut
/// down, it was killed) goes in now, and the new build starts with this
/// start's arguments. True when it took over: exit at once.
pub fn install_on_start(args: &[String]) -> bool {
    let Some(dir) = UPDATER_DIR.get() else {
        return false;
    };
    if super::pr_builds::running().is_some()
        || hydra_core::test_mode::block("update install on start")
    {
        return false;
    }
    let current = hydra_core::config::app_version();
    // a failure is logged and recorded: init() shows it, the next quit retries
    let Some(Ok(applied)) = hydra_update::apply::install_on_start(dir, current) else {
        return false;
    };
    // an installer starts the app itself once it's done
    let Some(program) = applied.relaunch else {
        return true;
    };
    match hydra_update::apply::relaunch_with(&program, std::process::id(), &forwarded(args)) {
        Ok(()) => true,
        Err(e) => {
            log::error!("Auto-update: could not start {}: {e}", program.display());
            false
        }
    }
}

/// This start's arguments for the build that replaces it, without the ones
/// that only meant something to this start.
fn forwarded(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == hydra_update::apply::UPDATED_FROM || arg == "--error-report" {
            it.next();
            continue;
        }
        out.push(arg.clone());
    }
    out
}

/// The new build is healthy (a minute of running, or a clean quit).
fn confirm() {
    hydra_update::health::confirm(&updater_dir(), hydra_core::config::app_version());
}

/// POST /neo/releases/health with what the updater saw, unless the user
/// turned the reports off.
fn send_reports(enabled: bool) {
    let dir = updater_dir();
    let reports = hydra_update::health::take_reports(&dir);
    if reports.is_empty() || !enabled {
        return;
    }
    let api = hydra_core::config::release_api_url();
    let url = format!("{}/neo/releases/health", api.trim().trim_end_matches('/'));
    std::thread::Builder::new()
        .name("update: reports".into())
        .spawn(move || {
            let client = hydra_update::client();
            let mut failed = Vec::new();
            for report in reports {
                let body = serde_json::json!({
                    "version": report.version,
                    "from": report.from,
                    "outcome": report.outcome,
                    "platform": hydra_update::releases::platform(),
                    "arch": hydra_update::releases::arch(),
                });
                let sent = client
                    .post(&url)
                    .json(&body)
                    .send()
                    .is_ok_and(|r| r.status().is_success());
                if !sent {
                    failed.push(report);
                }
            }
            hydra_update::health::requeue(&dir, failed);
        })
        .ok();
}

/// `--updated-from <pid>`: wait for the build that installed us to exit
/// before taking the single-instance lock. Call first thing in `main`.
pub fn wait_for_previous(args: &[String]) {
    if hydra_update::apply::wait_for_previous(args, Duration::from_secs(60)) {
        eprintln!("hydra: started by the updater");
    }
}

/// At startup: what the last install did, then the check for updates.
pub fn init(cx: &mut App) {
    let entity = cx.new(|_| AppUpdate {
        phase: Phase::Hidden,
        changed_at: Instant::now(),
    });
    cx.set_global(UpdateGlobal(entity));
    if let Ok(state) = std::env::var("HYDRA_DEV_UPDATE_STATE") {
        dev_state(&state, cx);
        return;
    }
    if super::pr_builds::running().is_some() {
        return;
    }
    let dir = updater_dir();
    let current = hydra_core::config::app_version().to_string();
    let previous_dir = dir.clone();
    ui_thread::spawn(
        "update: previous",
        move || hydra_update::apply::finish_previous(&previous_dir, &current),
        |result, cx| {
            if let Some(result) = result {
                if result.ok {
                    log::info!("Updated to version {}", result.version);
                } else {
                    hydra_update::health::push_report(
                        &updater_dir(),
                        hydra_update::health::Report {
                            version: result.version.clone(),
                            from: hydra_core::config::app_version().to_string(),
                            outcome: hydra_update::health::Outcome::InstallFailed,
                        },
                    );
                    log::error!(
                        "The update to {} failed: {}",
                        result.version,
                        result.error.as_deref().unwrap_or("unknown error")
                    );
                    set_phase(
                        Phase::Failed {
                            version: result.version,
                        },
                        cx,
                    );
                }
            }
            // an update an earlier run staged (this run's check may not get
            // that far): the tray can restart into it
            if has_update() {
                watch_idle();
            } else {
                // the update they announce is installed, or gone
                drop_notices();
            }
            check(cx);
            send_reports(reports_enabled());
            std::thread::Builder::new()
                .name("update: confirm".into())
                .spawn(|| {
                    std::thread::sleep(CONFIRM_AFTER);
                    confirm();
                    ui_thread::invoke(|_| send_reports(reports_enabled()));
                })
                .ok();
            // the periodic check for updates
            std::thread::Builder::new()
                .name("update: periodic check".into())
                .spawn(|| {
                    loop {
                        std::thread::sleep(UPDATE_CHECK_INTERVAL);
                        ui_thread::invoke(periodic_check);
                    }
                })
                .ok();
        },
    );
}

/// The time between periodic checks for updates.
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(50 * 60);

/// The periodic check: skipped while an update downloads or waits for
/// the restart (it would be the same version, and the indicator would go back
/// to downloading).
fn periodic_check(cx: &mut App) {
    let staged = PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    let busy = entity(cx).is_some_and(|e| {
        matches!(
            e.read(cx).phase,
            Phase::Downloading { .. } | Phase::Ready { .. }
        )
    });
    if !staged && !busy {
        check(cx);
    } else if staged {
        recheck_pending();
    }
}

/// A downloaded update waiting for the quit: dropped when the release
/// feed now withdraws it (pulled, halted), so the quit never installs it.
fn recheck_pending() {
    let Some(version) = PENDING
        .lock()
        .ok()
        .and_then(|p| p.as_ref().map(|p| p.staged.version.clone()))
    else {
        return;
    };
    let Ok(config) = Config::from_env() else {
        return;
    };
    let Some(url) = config.releases_feed.clone() else {
        return;
    };
    let dir = updater_dir();
    let early_access = app::preference(EARLY_ACCESS_PREF);
    std::thread::Builder::new()
        .name("update: recheck".into())
        .spawn(move || {
            let client = hydra_update::client();
            let manifests = match hydra_update::releases::fetch(&client, &url, &config) {
                Ok(manifests) => manifests,
                Err(e) => {
                    log::warn!("Auto-update: couldn't recheck {version}: {e}");
                    return;
                }
            };
            let install_id = hydra_update::health::install_id(&dir);
            let refused = hydra_update::health::refused(&dir);
            let client = hydra_update::releases::Client {
                current: hydra_core::config::app_version(),
                install_id: &install_id,
                early_access,
                refused: &refused,
                now: hydra_update::releases::now(),
            };
            let Some(reason) = hydra_update::releases::withdrawn(&manifests, &client, &version)
            else {
                return;
            };
            log::info!("Auto-update: {version} was withdrawn ({reason}), it won't be installed");
            let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            if pending
                .as_ref()
                .is_some_and(|p| p.staged.version == version)
            {
                *pending = None;
                drop(pending);
                hydra_update::stage::clear(&dir);
                ui_thread::invoke(|cx| {
                    drop_notices();
                    super::notifications::on_local_changed();
                    set_phase(Phase::Hidden, cx)
                });
            }
        })
        .ok();
}

/// The check for updates: the feed, then (when this copy can
/// install itself) the download and staging.
pub fn check(_cx: &mut App) {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(e) => {
            log::error!("Auto-update: {e}");
            return;
        }
    };
    if config.feed_url.is_none() && config.releases_feed.is_none() {
        log::info!("Auto-update: no release feed configured");
        return;
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let early_access = app::preference(EARLY_ACCESS_PREF);
    let dir = updater_dir();
    let current = hydra_core::config::app_version().to_string();
    std::thread::Builder::new()
        .name("update: check".into())
        .spawn(move || {
            run(config, early_access, dir, current);
            BUSY.store(false, Ordering::SeqCst);
        })
        .ok();
}

/// "Get updates early": prereleases, and stable releases before the
/// rollout reaches this install.
pub const EARLY_ACCESS_PREF: &str = "updateEarlyAccess";
/// "Send anonymous update reports" off.
pub const REPORTS_OFF_PREF: &str = "disableUpdateReports";

fn reports_enabled() -> bool {
    !app::preference(REPORTS_OFF_PREF)
}

/// The release this install should take, with the page a manual install
/// opens: hydra-api's release feed first, the latest.yml feed when that
/// fails.
fn find_release(
    client: &reqwest::blocking::Client,
    config: &Config,
    target: &Target,
    early_access: bool,
    dir: &std::path::Path,
    current: &str,
) -> Result<Option<(hydra_update::Release, Option<String>)>, String> {
    use hydra_update::releases::{self, Decision};
    let from_feed = config.releases_feed.as_deref().map(|url| -> Result<_, String> {
        let manifests = releases::fetch(client, url, config)?;
        let install_id = hydra_update::health::install_id(dir);
        let refused = hydra_update::health::refused(dir);
        let decision = releases::decide(
            &manifests,
            &releases::Client {
                current,
                install_id: &install_id,
                early_access,
                refused: &refused,
                now: releases::now(),
            },
        );
        let found = match decision {
            Decision::Offer(manifest) => {
                let page = releases::manual_page(&manifest, target);
                Ok(Some((releases::release(&manifest, target)?, page)))
            }
            Decision::UpToDate => {
                log::info!("Update for version {current} is not available");
                Ok(None)
            }
            Decision::Waiting { version, bucket, percentage } => {
                log::info!(
                    "Version {version} is rolling out ({percentage}%), this install is at {bucket}"
                );
                Ok(None)
            }
            Decision::Skipped { version, reason } => {
                log::info!("Version {version} is not offered: {reason}");
                Ok(None)
            }
        };
        // a download from an earlier run that is now withdrawn
        let client = releases::Client {
            current,
            install_id: &install_id,
            early_access,
            refused: &refused,
            now: releases::now(),
        };
        if let Some(staged) = hydra_update::stage::read(dir)
            && releases::withdrawn(&manifests, &client, &staged.version).is_some()
        {
            hydra_update::stage::clear(dir);
        }
        found
    });
    match from_feed {
        Some(Ok(found)) => return Ok(found),
        Some(Err(e)) if config.feed_url.is_some() => {
            log::warn!("Release feed failed ({e}), trying the update feed");
        }
        Some(Err(e)) => return Err(e),
        None => {}
    }
    let page = config.releases_page();
    let refused = hydra_update::health::refused(dir);
    Ok(hydra_update::check(client, config, target, current)?
        .filter(|r| {
            let rolled_back = refused.iter().any(|v| {
                hydra_update::manifest::version(v) == hydra_update::manifest::version(r.version())
            });
            if rolled_back {
                log::info!(
                    "Version {} is not offered: rolled back on this install",
                    r.version()
                );
            }
            !rolled_back
        })
        .map(|r| (r, page)))
}

fn run(config: Config, early_access: bool, dir: PathBuf, current: String) {
    let target = hydra_update::detect_target();
    if let Target::Manual { reason } = &target {
        log::info!("Auto-update: installs from the release page ({reason})");
    }
    let client = hydra_update::client();
    let (release, page) =
        match find_release(&client, &config, &target, early_access, &dir, &current) {
            Ok(Some(found)) => found,
            Ok(None) => return,
            Err(e) => {
                // the failed check is only logged; the indicator stays hidden
                log::error!("Check for updates failed: {e}");
                return;
            }
        };
    let version = release.version().to_string();
    log::info!("Found version {version} (url: {})", release.url);
    if !target.can_install() {
        ui_thread::invoke(move |cx| set_phase(Phase::Manual { version, page }, cx));
        return;
    }
    {
        let version = version.clone();
        ui_thread::invoke(move |cx| {
            set_phase(
                Phase::Downloading {
                    version,
                    progress: 0.0,
                },
                cx,
            )
        });
    }
    let mut shown = -1i32;
    let mut progress = |done: u64, total: Option<u64>| {
        let Some(total) = total.filter(|t| *t > 0) else {
            return;
        };
        let percent = ((done as f64 / total as f64) * 100.0).floor() as i32;
        if percent != shown {
            shown = percent;
            let version = version.clone();
            ui_thread::invoke(move |cx| {
                set_phase(
                    Phase::Downloading {
                        version,
                        progress: percent.clamp(0, 100) as f32 / 100.0,
                    },
                    cx,
                )
            });
        }
    };
    let cancel = AtomicBool::new(false);
    let staged = hydra_update::download::download(&client, &release, &dir, &mut progress, &cancel)
        .and_then(|path| hydra_update::stage::stage(&dir, &release, &path, &target));
    match staged {
        Ok(staged) => {
            *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending {
                updater_dir: dir,
                staged,
                target,
            });
            ui_thread::invoke(move |cx| ready(version, cx));
        }
        Err(e) => {
            log::error!("Error downloading the update {version}: {e}");
            ui_thread::invoke(move |cx| set_phase(Phase::Failed { version }, cx));
        }
    }
}

/// A downloaded update: the indicator, then the notification once.
fn ready(version: String, cx: &mut App) {
    set_phase(
        Phase::Ready {
            version: version.clone(),
        },
        cx,
    );
    if std::env::var_os("HYDRA_DEV_UPDATE_RESTART").is_some() {
        log::info!("Auto-update: HYDRA_DEV_UPDATE_RESTART, restarting");
        restart(cx);
        return;
    }
    watch_idle();
    if NOTIFIED.swap(true, Ordering::SeqCst) {
        return;
    }
    let title = app::tr_with_string(
        "notifications.new_update_available",
        &[("version", version.into())],
    );
    let body = app::tr_string("notifications.restart_to_install_update");
    let mut notice = Notice::new(Kind::Update, title.clone(), body.clone());
    notice.on_click = Some(Rc::new(restart));
    crate::notices::push(notice, cx);
    drop_notices();
    super::notify::create_local(NOTICE, &title, &body, None, None);
}

/// The type of the notice that an update is ready.
const NOTICE: &str = "UPDATE_AVAILABLE";

fn drop_notices() {
    if let Err(error) = hydra_core::local_notifications::delete_type(&app::db(), NOTICE) {
        log::error!("Failed to delete the update notices: {error}");
    }
}

/// The indicator's retry: check and download again (a finished download in
/// the cache is reused).
pub fn try_again(cx: &mut App) {
    if let Some(entity) = entity(cx)
        && let Phase::Failed { .. } = entity.read(cx).phase
    {
        set_phase(Phase::Hidden, cx);
    }
    check(cx);
}

/// Something to install on the way out: staged by this run, or waiting on
/// disk from an earlier one.
fn has_update() -> bool {
    PENDING.lock().map(|p| p.is_some()).unwrap_or(false)
        || UPDATER_DIR.get().is_some_and(|dir| {
            hydra_update::apply::waiting(dir, hydra_core::config::app_version()).is_some()
        })
}

/// Restarts into the update: quit; the install and the new start happen on
/// the way out ([`on_exit`]).
pub fn restart(cx: &mut App) {
    restart_or(cx, |_| {});
}

/// [`restart`], and `refused` when Hydra has to stay open. False when it
/// didn't start.
pub fn restart_or(cx: &mut App, refused: impl FnOnce(&mut App) + Send + 'static) -> bool {
    if !has_update() {
        log::warn!("Auto-update: restart asked with nothing staged");
        return false;
    }
    restart_app(cx, refused)
}

pub fn restart_app(cx: &mut App, refused: impl FnOnce(&mut App) + Send + 'static) -> bool {
    let started = super::main_window::quit_or(
        cx,
        Box::new(|cx| {
            RESTART.store(false, Ordering::SeqCst);
            refused(cx);
        }),
    );
    if started {
        RESTART.store(true, Ordering::SeqCst);
    }
    started
}

/// How often a Hydra in the tray with an update waiting looks for a quiet
/// moment to restart. The thread only sleeps in between: no frames.
const IDLE_CHECK: Duration = Duration::from_secs(60);
/// How long the window has to have been in the tray first, so closing it
/// and opening it again right away never races a restart.
const IDLE_IN_TRAY: Duration = Duration::from_secs(2 * 60);

/// HYDRA_DEV_UPDATE_IDLE_SECS, for both waits.
fn dev_idle() -> Option<Duration> {
    std::env::var("HYDRA_DEV_UPDATE_IDLE_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .map(Duration::from_secs)
}

fn idle_check() -> Duration {
    dev_idle().unwrap_or(IDLE_CHECK)
}

fn idle_in_tray() -> Duration {
    dev_idle().unwrap_or(IDLE_IN_TRAY)
}

/// Watches for [`idle_restart`] once an update is ready, or at startup when
/// one waits on disk (once per run).
fn watch_idle() {
    if IDLE_WATCH.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("update: idle restart".into())
        .spawn(|| {
            loop {
                std::thread::sleep(idle_check());
                if RESTART.load(Ordering::SeqCst) {
                    return;
                }
                ui_thread::invoke(idle_restart);
            }
        })
        .ok();
}

/// Hydra waits hidden in the tray with an update ready: restart into it
/// unseen, back to the tray, once nothing would be cut short. Not while a
/// game runs (its playtime), a download or an extraction runs, or another
/// Hydra window (Big Picture, friends, chat) is open.
fn idle_restart(cx: &mut App) {
    // last: it looks at the disk
    if RESTART.load(Ordering::SeqCst) || !quiet_in_tray(cx) || !has_update() {
        return;
    }
    log::info!("Auto-update: Hydra is idle in the tray, restarting into the update");
    RESTART.store(true, Ordering::SeqCst);
    RESTART_HIDDEN.store(true, Ordering::SeqCst);
    let quiet = super::quit::Quiet {
        // asked again once Epic's operations stopped: the user may be back
        proceed: |cx| quiet_in_tray(cx),
        // Epic's operations wouldn't stop, or the user came back while
        // nothing had been stopped yet: stay, and a later check tries again
        refused: |_| {
            log::info!("Auto-update: the restart from the tray was called off");
            RESTART.store(false, Ordering::SeqCst);
            RESTART_HIDDEN.store(false, Ordering::SeqCst);
        },
    };
    if !super::quit::request_quietly(cx, quiet) {
        (quiet.refused)(cx);
    }
}

/// Nothing a restart would cut short, and nobody would see it: the window
/// has waited in the tray long enough, no game runs (its playtime), no
/// download or extraction runs, and no other Hydra window (Big Picture,
/// friends, chat) is open.
fn quiet_in_tray(cx: &App) -> bool {
    super::main_window::in_tray_for().is_some_and(|d| d >= idle_in_tray())
        && !crate::big_picture::is_open()
        && !crate::friends_window::is_open()
        && !crate::chat_window::is_open()
        && super::games::running_keys().is_empty()
        && !super::downloads::busy(cx)
}

/// The manual-only indicator: the release page in the browser.
pub fn open_release_page(cx: &mut App) {
    if let Some(entity) = entity(cx)
        && let Phase::Manual {
            page: Some(page), ..
        } = &entity.read(cx).phase
    {
        super::checkout::open_external(page);
    }
}

/// The program this run came from (for a restart whose install failed).
fn current_program() -> Option<PathBuf> {
    hydra_update::running_program()
}

pub fn relaunch_current() {
    if let Some(program) = current_program()
        && let Err(e) = hydra_update::apply::relaunch(&program, std::process::id())
    {
        log::error!("Could not restart {}: {e}", program.display());
    }
}

/// The last step of quitting, after everything else let go of its files:
/// install the staged update, then start the new build when this was a
/// restart.
pub fn on_exit() {
    if super::pr_builds::running().is_some() {
        if !super::pr_builds::launch_on_exit() && RESTART.load(Ordering::SeqCst) {
            relaunch_current();
        }
        log::logger().flush();
        return;
    }
    // a clean quit: this build works
    if UPDATER_DIR.get().is_some() {
        confirm();
    }
    if super::pr_builds::launch_on_exit() {
        log::logger().flush();
        return;
    }
    if hydra_core::test_mode::block("update install on quit") {
        return;
    }
    let current = hydra_core::config::app_version();
    // staged by this run, else one an earlier run left (this run's check
    // failed, or never got that far)
    let pending = PENDING.lock().ok().and_then(|mut p| p.take()).or_else(|| {
        let dir = UPDATER_DIR.get()?.clone();
        hydra_update::apply::waiting(&dir, current).map(|(staged, target)| Pending {
            updater_dir: dir,
            staged,
            target,
        })
    });
    let restart = RESTART.load(Ordering::SeqCst);
    let Some(pending) = pending else {
        if restart {
            relaunch_current();
        }
        log::logger().flush();
        return;
    };
    log::info!(
        "Auto-update: installing {} on {}",
        pending.staged.version,
        if restart { "restart" } else { "quit" }
    );
    let relaunch = match hydra_update::apply::apply(
        &pending.updater_dir,
        &pending.staged,
        &pending.target,
        restart,
        current,
    ) {
        Ok(applied) => applied.relaunch,
        // the old build comes back and shows the failure
        Err(_) => current_program(),
    };
    // back to the tray, unless the window came back during the quit
    let hidden =
        RESTART_HIDDEN.load(Ordering::SeqCst) && super::main_window::in_tray_for().is_some();
    let args = if hidden {
        vec!["--hidden".to_string()]
    } else {
        Vec::new()
    };
    if restart
        && let Some(program) = relaunch
        && let Err(e) = hydra_update::apply::relaunch_with(&program, std::process::id(), &args)
    {
        log::error!("Auto-update: could not start {}: {e}", program.display());
    }
    log::logger().flush();
}

/// HYDRA_DEV_UPDATE_STATE: the indicator's states without a feed.
fn dev_state(state: &str, cx: &mut App) {
    let version = "4.5.0".to_string();
    let phase = match state {
        "manual" => Phase::Manual {
            version,
            page: Some("https://github.com/hydralauncher/hydra/releases/latest".into()),
        },
        "downloading" => Phase::Downloading {
            version,
            progress: 0.65,
        },
        "ready" => Phase::Ready { version },
        "failed" => Phase::Failed { version },
        "flow" => {
            // downloading 0 -> 100% over 5s, then ready
            cx.spawn(async move |cx| {
                for step in 0..=50 {
                    cx.update(|cx| {
                        set_phase(
                            Phase::Downloading {
                                version: "4.5.0".into(),
                                progress: step as f32 / 50.0,
                            },
                            cx,
                        )
                    });
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                }
                cx.update(|cx| {
                    set_phase(
                        Phase::Ready {
                            version: "4.5.0".into(),
                        },
                        cx,
                    )
                });
            })
            .detach();
            return;
        }
        other => {
            log::warn!("HYDRA_DEV_UPDATE_STATE: unknown state {other:?}");
            return;
        }
    };
    set_phase(phase, cx);
}

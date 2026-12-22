//! The library's account sync:
//! - the upload at startup and after sign-in (`upload_games_batch`): the
//!   library page shows its loading state while the library is still empty
//!   and the sync runs
//! - the merge with the account's library: one plain merge per account at a
//!   time; callers that arrive mid-run wait for one follow-up run
//! - the merge unless fresh, behind `refresh_library_assets` (the library
//!   page, 60s)
//! - the account's download sources (`sync_download_sources_from_api`)
//! - the rest of sign-in (`on_signed_in`): the user's profile, then the
//!   upload and the sources.
//!
//! Work runs on worker threads; results come back to the UI thread.
//! `HYDRA_LIBRARY_SYNC_DRY_RUN=1` prints the upload instead of sending it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::api::{HydraApi, Options};
use hydra_core::library_sync::{self as sync, MergeContext, MergeStop};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

use crate::{app, ui_thread};

/// How long a finished merge keeps the library page from merging again.
const REMOTE_LIBRARY_FRESH: Duration = Duration::from_secs(60);

type Waiter = Box<dyn FnOnce(bool, &mut App)>;

struct PlainMerge {
    waiters: Vec<Waiter>,
    /// Callers that arrived mid-run: they wait for one follow-up run.
    next: Option<Vec<Waiter>>,
}

#[derive(Default)]
struct State {
    /// Syncs running (the library page's loading state)
    active_syncs: usize,
    /// The plain merges running, by auth generation
    merges: HashMap<u64, PlainMerge>,
    /// When each generation's last plain merge finished
    completed_at: HashMap<u64, Instant>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// Whether the cached user's subscription is active.
pub fn has_active_subscription() -> bool {
    subscription_active(app::user_details().as_ref())
}

fn subscription_active(user: Option<&Value>) -> bool {
    user.and_then(|u| u.get("subscription"))
        .and_then(|s| s.get("expiresAt"))
        .and_then(sync::date_ms)
        .is_some_and(|expires| expires > chrono::Utc::now().timestamp_millis())
}

/// Startup: the upload + merge and the download sources.
pub fn init(cx: &mut App) {
    upload_games_batch(cx);
    sync_download_sources_from_api(has_active_subscription());
    check_download_sources();
    // the Steam sync (once per session, signed in and linked)
    if app::api().is_logged_in() {
        super::steam_sync::start_on_startup();
    }
}

/// After sign-in stored the session: the user's profile (the
/// subscription), then the upload and the account's download sources.
pub fn on_signed_in() {
    let api = app::api();
    let generation = api.auth_generation();
    ui_thread::spawn(
        "library-sync-signin",
        move || {
            api.get(
                "/profile/me",
                &hydra_core::api::me_query(),
                Options::default(),
            )
        },
        move |me, cx| {
            if !app::api().is_generation_current(generation) {
                return;
            }
            let subscribed = match &me {
                Ok(user) => subscription_active(Some(user)),
                Err(error) => {
                    log::error!("Failed to get logged user: {error}");
                    has_active_subscription()
                }
            };
            super::steam_sync::start_on_startup();
            upload_games_batch(cx);
            sync_download_sources_from_api(subscribed);
        },
    );
}

/// The library page shows its loading state while this runs and the
/// library is empty.
pub fn is_syncing() -> bool {
    with(|s| s.active_syncs > 0)
}

/// A sync begins.
fn track_begin(cx: &mut App) {
    let first = with(|s| {
        s.active_syncs += 1;
        s.active_syncs == 1
    });
    if first {
        cx.refresh_windows();
    }
}

/// A sync ends: the last one reloads the library.
fn track_end(cx: &mut App) {
    let last = with(|s| {
        s.active_syncs = s.active_syncs.saturating_sub(1);
        s.active_syncs == 0
    });
    if last {
        crate::shell::reload_library(cx);
        cx.refresh_windows();
    }
}

/// The library (and with it the hidden games) read again.
fn library_batch_complete(cx: &mut App) {
    crate::shell::reload_library(cx);
}

/// Games without a remote id go up, then the account library merges in.
pub fn upload_games_batch(cx: &mut App) {
    let (db, api) = (app::db(), app::api());
    if !api.is_logged_in() {
        return;
    }
    track_begin(cx);
    let generation = api.auth_generation();
    let epic_context = super::epic::auth_context();
    ui_thread::spawn(
        "library-upload",
        move || {
            // Epic imports of another account (or none) go before anything
            // is sent
            let epic_current = || super::epic::auth_context() == epic_context;
            let cleared = hydra_epic::imports::clear_stale_imports(
                &db,
                epic_context.as_ref(),
                hydra_epic::imports::LinkFilter::Any,
                &epic_current,
            );
            if cleared > 0 {
                log::info!("[library-sync] cleared {cleared} stale Epic imports");
            }
            if !epic_current() {
                return false;
            }
            let current = || api.is_generation_current(generation);
            // a Big Picture test run never pushes the library
            let upload =
                if hydra_core::test_mode::skip("library upload (POST /profile/games/batch)") {
                    Ok(0)
                } else {
                    sync::upload_local_games(&db, &api, &current)
                };
            match upload {
                Ok(0) => {}
                Ok(sent) if sync::dry_run() => {
                    eprintln!("[library-sync] dry run: {sent} games printed, none sent")
                }
                Ok(sent) => log::info!("[library-sync] uploaded {sent} games"),
                Err(error) => log::error!("[library-sync] upload: {error}"),
            }
            current()
        },
        move |still_current, cx| {
            if !still_current {
                track_end(cx);
                return;
            }
            merge_for(
                generation,
                Box::new(move |ok, cx| {
                    if app::api().auth_generation() == generation {
                        crate::services::achievements::after_sign_in_upload();
                    }
                    if ok && app::api().auth_generation() == generation {
                        crate::services::achievements::after_library_sync();
                    }
                    library_batch_complete(cx);
                    track_end(cx);
                }),
                cx,
            );
        },
    );
}

fn merge_for(generation: u64, done: Waiter, cx: &mut App) {
    let running = with(|s| match s.merges.get_mut(&generation) {
        Some(merge) => {
            merge.next.get_or_insert_with(Vec::new).push(done);
            None
        }
        None => Some(done),
    });
    if let Some(done) = running {
        start_plain_merge(generation, vec![done], cx);
    }
}

fn start_plain_merge(generation: u64, waiters: Vec<Waiter>, _cx: &mut App) {
    let (db, api) = (app::db(), app::api());
    with(|s| {
        s.merges.insert(
            generation,
            PlainMerge {
                waiters,
                next: None,
            },
        )
    });
    let can_reconcile = api.is_logged_in() && has_active_subscription();
    ui_thread::spawn(
        "library-merge",
        move || merge_blocking(&db, &api, generation, can_reconcile, None),
        move |ok, cx| finish_plain_merge(generation, ok, cx),
    );
}

fn finish_plain_merge(generation: u64, ok: bool, cx: &mut App) {
    let Some(merge) = with(|s| {
        if ok {
            s.completed_at.insert(generation, Instant::now());
        }
        s.merges.remove(&generation)
    }) else {
        return;
    };
    if ok && app::api().auth_generation() == generation {
        crate::services::achievements::after_library_sync();
    }
    for waiter in merge.waiters {
        waiter(ok, cx);
    }
    if let Some(next) = merge.next {
        start_plain_merge(generation, next, cx);
    }
}

/// One merge with the account's library, on this thread: true when the
/// whole merge ran for the same account. `progress` is the Steam sync's.
pub fn merge_blocking(
    db: &Db,
    api: &HydraApi,
    generation: u64,
    can_reconcile_custom_artwork: bool,
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> bool {
    let started = Instant::now();
    let current = || api.is_generation_current(generation);
    let ctx = MergeContext {
        can_reconcile_custom_artwork,
        auth: sync::auth_context(db),
        current: &current,
        progress,
        epic_connection_id: None,
    };
    match sync::merge_with_remote_games(db, api, &ctx) {
        Ok(report) => {
            log::info!(
                "[library-sync] merged {} remote games ({} new, {} updated, {} Steam imports hidden, {} Epic removed) in {:?}",
                report.remote_games,
                report.created,
                report.updated,
                report.hidden_steam_imports,
                report.epic_removed,
                started.elapsed()
            );
            true
        }
        // Keep the local library when the remote sync fails.
        Err(MergeStop::Api(hydra_core::api::ApiError::NotLoggedIn)) => false,
        Err(error) => {
            log::error!("[library-sync] merge stopped: {error}");
            false
        }
    }
}

/// The library page opening: a merge unless one finished in the last 60s,
/// then the library loads again.
pub fn refresh_library_assets(cx: &mut App) {
    let api = app::api();
    if !api.is_logged_in() {
        return;
    }
    let generation = api.auth_generation();
    let fresh = with(|s| {
        !s.merges.contains_key(&generation)
            && s.completed_at
                .get(&generation)
                .is_some_and(|at| at.elapsed() < REMOTE_LIBRARY_FRESH)
    });
    if fresh {
        library_batch_complete(cx);
    } else {
        merge_for(generation, Box::new(|_, cx| library_batch_complete(cx)), cx);
    }
}

/// At startup: the download sources' migration, their sync, then their
/// check for changes; a change reloads the library, so the sidebar's "+N"
/// badges follow.
fn check_download_sources() {
    let (db, api) = (app::db(), app::api());
    ui_thread::spawn(
        "download-sources-check",
        move || {
            if !hydra_core::test_mode::skip("download source migration (POST /download-sources)") {
                hydra_core::download_sources_changes::migrate(&db, &api, sync::dry_run());
            }
            if let Err(error) = hydra_core::download_sources_changes::sync(&db, &api) {
                log::error!("Failed to sync download sources: {error}");
            }
            hydra_core::download_sources_changes::check(&db, &api)
        },
        |outcome, cx| {
            if outcome.changed() {
                crate::shell::reload_library(cx);
            }
        },
    );
}

/// The account's download sources that aren't stored yet (subscribers
/// only).
pub fn sync_download_sources_from_api(subscribed: bool) {
    let (db, api) = (app::db(), app::api());
    if !api.is_logged_in() || !subscribed {
        return;
    }
    std::thread::spawn(move || {
        let profile_sources = match api.get("/profile/download-sources", &[], Options::default()) {
            Ok(Value::Array(sources)) => sources,
            Ok(_) => Vec::new(),
            Err(error) => {
                log::error!("Failed to sync download sources from API: {error}");
                return;
            }
        };
        let existing: Vec<Value> = db.values(keys::DOWNLOAD_SOURCES).unwrap_or_default();
        let urls: Vec<&str> = existing
            .iter()
            .filter_map(|s| s.get("url").and_then(Value::as_str))
            .collect();
        for source in &profile_sources {
            let url = source
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if urls.contains(&url) {
                continue;
            }
            let Some(mut stored) = source.as_object().cloned() else {
                continue;
            };
            stored.insert("isRemote".into(), json!(true));
            stored.insert(
                "createdAt".into(),
                json!(hydra_core::library_actions::now_iso()),
            );
            let id = match source.get("id") {
                Some(Value::String(id)) => id.clone(),
                Some(other) => other.to_string(),
                None => "undefined".into(),
            };
            match db.put_in(keys::DOWNLOAD_SOURCES, &id, &Value::Object(stored)) {
                Ok(()) => log::info!("Synced download source from profile: {url}"),
                Err(error) => log::error!("Failed to sync download source {url}: {error}"),
            }
        }
    });
}

//! The grouped souvenir upload queue in the app: the worker
//! (hydra_core::souvenir_worker) installed with its hooks, the sync details
//! for the cleanup modal, and the Souvenirs tab's sync banner with its
//! cleanup modal.
//!
//! The queue lives in LevelDB (`pending-grouped-achievement-souvenirs`, the
//! same records the Electron app writes). Uploads honor
//! `HYDRA_SOUVENIR_DRY_RUN` (hydra_core::dry_run::souvenirs).
//!
//! `HYDRA_DEV_SOUVENIR_SYNC_MOCK=<screenshot path>`: the worker runs over
//! two records for the signed-in user kept in memory (one pending with an
//! error, one failed) instead of the queue, always as a dry run, to check
//! the banner, Retry and the cleanup modal.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, RenderImage,
    SharedString, StatefulInteractiveElement, Styled, Window, div, img, prelude::*, px, svg,
};
use hydra_core::souvenir_sync::{self as logic, SyncStatus};
use hydra_core::souvenir_worker::host::{ApiHost, Hooks};
use hydra_core::souvenir_worker::{
    self as worker, DbStore, Event, MemoryStore, Pending, Store, Worker,
};
use hydra_db::{Db, keys};
use serde_json::Value;

use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, hex, white};
use crate::ui_thread;

// ---- the worker -------------------------------------------------------------------

/// One record for the cleanup modal.
#[derive(Clone, Debug)]
struct SyncItem {
    game_key: String,
    screenshot_path: String,
    game_title: Option<String>,
    game_icon_url: Option<String>,
    /// (display name, icon url)
    achievements: Vec<(String, Option<String>)>,
    last_error_code: Option<String>,
}

/// The dev mock's records (`HYDRA_DEV_SOUVENIR_SYNC_MOCK`).
fn mock_records(path: &str, owner: &str) -> Vec<Pending> {
    let record = |value: Value| serde_json::from_value::<Pending>(value).ok();
    [
        record(serde_json::json!({
            "clientId": "mock-1", "ownerId": owner, "remoteGameId": "mock-remote",
            "gameKey": "steam:1091500", "screenshotPath": path,
            "capturedAt": 1_790_000_000_000i64,
            "achievements": [
                { "name": "ACH_A", "unlockTime": 1 },
                { "name": "ACH_B", "unlockTime": 2 },
            ],
            "status": "pending", "attemptCount": 3, "lastErrorCode": "game/not-found",
            "lastAttemptAt": app::now_ms(),
        })),
        record(serde_json::json!({
            "clientId": "mock-2", "ownerId": owner, "remoteGameId": "mock-remote",
            "gameKey": "steam:0", "screenshotPath": format!("{path}.missing"),
            "capturedAt": 1_789_000_000_000i64,
            "achievements": [{ "name": "UNKNOWN", "unlockTime": 1 }],
            "status": "terminal", "attemptCount": 20, "lastErrorCode": "concurrent_update",
            "lastAttemptAt": app::now_ms(),
        })),
    ]
    .into_iter()
    .flatten()
    .collect()
}

struct AppHooks;

impl Hooks for AppHooks {
    fn publish(&self, event: Event) {
        ui_thread::invoke(move |cx| {
            with(|s| match event {
                // on-achievement-souvenir-sync-status
                Event::Status(status) => s.status = status,
                // on-achievement-souvenir-sync-completed: the tab reloads
                Event::Completed(_) => s.completed = true,
                // on-achievement-souvenir-screenshots-missing: the tab's toast
                Event::ScreenshotsMissing(count) => s.missing += count,
            });
            cx.refresh_windows();
        });
    }

    fn synced(&self, response: &Value, generation: Option<u64>) {
        crate::services::achievements::reconcile(response, generation);
    }
}

/// The app's worker over the queue (or the dev mock), started; it runs
/// once now when signed in.
fn install_worker() {
    let core = app::core();
    let store: Arc<dyn Store> = match std::env::var("HYDRA_DEV_SOUVENIR_SYNC_MOCK") {
        Ok(path) => {
            let owner = owner().unwrap_or_default();
            Arc::new(MemoryStore::with(mock_records(&path, &owner)))
        }
        Err(_) => Arc::new(DbStore(core.db.clone())),
    };
    let host = ApiHost::new(
        core.db.clone(),
        core.api.clone(),
        hydra_store::http_client(),
        Box::new(AppHooks),
    );
    worker::install(Worker::new(store, Box::new(host)));
    if core.api.is_logged_in() {
        worker::trigger();
    }
}

/// The subscription after a fresh /profile/me: a renewed subscription resumes the paused records, else the queue runs.
pub fn on_user_refreshed(user: &Value) {
    let Some(worker) = worker::get() else { return };
    let id = user
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let expires_at = user
        .get("subscription")
        .and_then(|s| s.get("expiresAt"))
        .and_then(Value::as_str)
        .and_then(hydra_core::library::parse_iso_millis);
    if id.is_empty() || !expires_at.is_some_and(|at| at > app::now_ms()) {
        return;
    }
    std::thread::spawn(move || {
        if !worker.resume_after_subscription_refresh(&id, expires_at) {
            worker.trigger();
        }
    });
}

/// The signed-in user's id.
fn owner() -> Option<String> {
    if !app::api().is_logged_in() {
        return None;
    }
    app::user_details()
        .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.is_empty())
}

/// The owner's records, newest first, with the game and the achievements' names and icons (worker thread).
fn details(
    store: &Arc<dyn Store>,
    db: &Arc<Db>,
    api: &Arc<hydra_core::api::HydraApi>,
    owner: &str,
) -> (SyncStatus, Vec<SyncItem>) {
    let all = store.list();
    let status = worker::status_of(&all, owner);
    let mut owned: Vec<&Pending> = all.iter().filter(|r| r.owner_id == owner).collect();
    owned.sort_by_key(|r| std::cmp::Reverse(r.captured_at));
    // one metadata lookup per game
    let mut catalogues: HashMap<String, Vec<Value>> = HashMap::new();
    let items = owned
        .into_iter()
        .map(|record| {
            let game_key = record.game_key.clone();
            let (shop, object_id) = game_key.split_once(':').unwrap_or((&game_key, ""));
            let game: Option<Value> = db.get_in(keys::GAMES, &game_key);
            let catalogue = catalogues.entry(game_key.clone()).or_insert_with(|| {
                if game.is_none() {
                    return Vec::new();
                }
                let memory = hydra_core::achievement_store::memory();
                hydra_core::achievement_store::game_achievement_data(
                    api, db, memory, shop, object_id, true,
                )
                .unwrap_or_else(|_| {
                    memory
                        .get(shop, object_id)
                        .map(|e| e.definitions)
                        .unwrap_or_default()
                })
            });
            let achievements = record
                .achievements
                .iter()
                .map(|a| {
                    let name = a.get("name").and_then(Value::as_str).unwrap_or_default();
                    let entry = catalogue.iter().find(|d| {
                        hydra_core::achievement_store::definition_key(d) == name.to_uppercase()
                    });
                    let display = entry
                        .and_then(|e| e.get("displayName").and_then(Value::as_str))
                        .filter(|s| !s.is_empty())
                        .unwrap_or(name)
                        .to_string();
                    let icon = entry
                        .and_then(|e| e.get("icon").and_then(Value::as_str))
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    (display, icon)
                })
                .collect();
            let icon = game
                .as_ref()
                .and_then(|g| {
                    g.get("customIconUrl")
                        .filter(|v| v.as_str().is_some_and(|s| !s.is_empty()))
                        .or_else(|| g.get("iconUrl"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .filter(|s| !s.is_empty());
            SyncItem {
                game_key: game_key.clone(),
                screenshot_path: record.screenshot_path.clone(),
                game_title: game
                    .as_ref()
                    .and_then(|g| g.get("title").and_then(Value::as_str))
                    .map(str::to_string),
                game_icon_url: icon,
                achievements,
                last_error_code: record.last_error_code.clone(),
            }
        })
        .collect();
    (status, items)
}

// ---- the banner's state ---------------------------------------------------------------

#[derive(Default)]
struct State {
    status: SyncStatus,
    retrying: bool,
    loading_details: bool,
    cleaning: bool,
    items: Vec<SyncItem>,
    /// path or url -> image (None when it failed)
    images: HashMap<String, Option<Arc<RenderImage>>>,
    generation: u64,
    modal: Option<ModalAnim>,
    /// a run synced souvenirs (the Souvenirs tab reloads)
    completed: bool,
    /// records dropped for a missing screenshot (the Souvenirs tab's toast)
    missing: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn ts(key: &str) -> SharedString {
    tr(&format!("settings.{key}"))
}

/// t(key, { count }): i18next picks the _one/_other form.
fn ts_count(key: &str, count: u32) -> String {
    app::i18n().t_count(&format!("settings.{key}"), count as f64, &[])
}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| Cleanup {
        focus: cx.focus_handle(),
        list: gpui::ScrollHandle::new(),
    });
    cx.set_global(CleanupGlobal(entity));
    install_worker();
}

/// The profile opened: read the queue for the signed-in user's own
/// profile; news from before is dropped.
pub fn refresh(me: bool) {
    let status = match (me, worker::get()) {
        (true, Some(worker)) => worker.status(),
        _ => SyncStatus::default(),
    };
    with(|s| {
        s.status = status;
        s.completed = false;
        s.missing = 0;
    });
}

/// The Souvenirs tab on the own profile takes the worker's news: whether
/// to reload the list (sync-completed), and the toast for screenshots
/// that went missing.
pub fn take_news(me: bool, cx: &mut App) -> bool {
    let (completed, missing) = with(|s| {
        (
            std::mem::take(&mut s.completed),
            std::mem::take(&mut s.missing),
        )
    });
    if !me {
        return false;
    }
    if missing > 0 {
        let text = ts_count("souvenir_sync_screenshot_missing", missing);
        cx.defer(move |cx| toast::error(text, cx));
    }
    completed
}

/// A worker call that panics comes back as None (the caller toasts it)
/// instead of leaving the banner busy.
fn caught<R>(f: impl FnOnce() -> R) -> Option<R> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// Retry: the owner's records back in the queue, paused ones with a fresh
/// active subscription, then a run.
fn retry(cx: &mut App) {
    if with(|s| s.retrying) {
        return;
    }
    let Some(worker) = worker::get() else { return };
    with(|s| s.retrying = true);
    cx.refresh_windows();
    ui_thread::spawn(
        "souvenir-sync-retry",
        move || caught(move || worker.retry()),
        |result: Option<worker::RetryResult>, cx| {
            // the worker call panicked: souvenir_sync_retry_failed
            let Some(result) = result else {
                with(|s| s.retrying = false);
                toast::error(ts("souvenir_sync_retry_failed"), cx);
                cx.refresh_windows();
                return;
            };
            with(|s| {
                s.retrying = false;
                s.status = result.status.clone();
            });
            let remaining = result.status.total();
            // the screenshots-missing toast says it
            if result.missing_screenshots > 0 {
            } else if remaining == 0 {
                toast::success(ts("souvenir_sync_retry_succeeded"), cx);
            } else {
                let message = logic::message(&result.status);
                toast::error(ts_count(message.key, remaining), cx);
            }
            cx.refresh_windows();
        },
    );
}

/// Open the cleanup: the records with their previews, then the modal.
fn open_cleanup(cx: &mut App) {
    if with(|s| s.loading_details) {
        return;
    }
    let (Some(owner), Some(worker)) = (owner(), worker::get()) else {
        return;
    };
    let (db, api) = (app::db(), app::api());
    with(|s| s.loading_details = true);
    cx.refresh_windows();
    ui_thread::spawn(
        "souvenir-sync-details",
        move || caught(move || details(worker.store(), &db, &api, &owner)),
        |result: Option<(SyncStatus, Vec<SyncItem>)>, cx| {
            let Some((status, items)) = result else {
                with(|s| s.loading_details = false);
                toast::error(ts("souvenir_sync_cleanup_load_failed"), cx);
                cx.refresh_windows();
                return;
            };
            let open = !items.is_empty();
            let generation = with(|s| {
                s.loading_details = false;
                s.status = status;
                s.generation += 1;
                s.items = items
                    .into_iter()
                    .map(|mut item| {
                        // the library row's icon
                        let (shop, object_id) = item
                            .game_key
                            .split_once(':')
                            .unwrap_or((&item.game_key, ""));
                        if let Some(group) = app::find_library_game(shop, object_id)
                            && let Some(icon) = group
                                .game
                                .str("customIconUrl")
                                .filter(|s| !s.is_empty())
                                .or_else(|| group.game.str("iconUrl"))
                                .filter(|s| !s.is_empty())
                        {
                            item.game_icon_url = Some(icon.to_string());
                        }
                        item
                    })
                    .collect();
                s.images.clear();
                if open {
                    s.modal = Some(ModalAnim::opening());
                }
                s.generation
            });
            load_previews(generation);
            cx.refresh_windows();
        },
    );
}

/// The previews: the local screenshot at 184px, the game and achievement icons.
fn load_previews(generation: u64) {
    let jobs = with(|s| {
        let mut jobs: Vec<(String, String, u32)> = Vec::new();
        for item in &s.items {
            jobs.push((
                format!("local:{}", item.screenshot_path),
                item.screenshot_path.clone(),
                184,
            ));
            if let Some(url) = &item.game_icon_url {
                jobs.push((url.clone(), url.clone(), 32));
            }
            for (_, icon) in &item.achievements {
                if let Some(url) = icon {
                    jobs.push((url.clone(), url.clone(), 24));
                }
            }
        }
        jobs.sort_by(|a, b| a.0.cmp(&b.0));
        jobs.dedup_by(|a, b| a.0 == b.0);
        jobs
    });
    let scale = app::scale();
    for (key, source, width) in jobs {
        app::loader().run(move |http| {
            let source: hydra_media::images::Source = if source.starts_with("http") {
                source.into()
            } else {
                std::path::PathBuf::from(source.strip_prefix("local:").unwrap_or(&source)).into()
            };
            let device = (width as f32 * scale).ceil() as u32;
            let image = hydra_media::images::fetch(http, &source)
                .and_then(|bytes| hydra_media::images::open_bytes(&bytes))
                .map(|img| {
                    let img = if img.width() > device {
                        hydra_anim::resize::resize(
                            &img,
                            device,
                            u32::MAX,
                            ::image::imageops::FilterType::CatmullRom,
                        )
                    } else {
                        img
                    };
                    crate::images::render_image(img.to_rgba8())
                });
            ui_thread::invoke(move |cx| {
                if with(|s| s.generation) != generation {
                    return;
                }
                with(|s| s.images.insert(key, image));
                cx.refresh_windows();
            });
        });
    }
}

/// Clean up: every record of the owner and its screenshot go away.
fn confirm_cleanup(cx: &mut App) {
    if with(|s| s.cleaning) {
        return;
    }
    let Some(worker) = worker::get() else { return };
    with(|s| s.cleaning = true);
    cx.refresh_windows();
    ui_thread::spawn(
        "souvenir-sync-cleanup",
        move || caught(move || worker.cleanup()),
        |result: Option<worker::CleanupResult>, cx| {
            let Some(result) = result else {
                with(|s| s.cleaning = false);
                toast::error(ts("souvenir_sync_cleanup_failed"), cx);
                cx.refresh_windows();
                return;
            };
            with(|s| {
                s.cleaning = false;
                s.status = result.status;
                if let Some(modal) = s.modal.as_mut() {
                    modal.close();
                }
            });
            let failed = result.failed_file_paths.len() as u32;
            if failed > 0 {
                toast::error(ts_count("souvenir_sync_cleanup_files_failed", failed), cx);
            } else {
                toast::success(
                    ts_count("souvenir_sync_cleanup_succeeded", result.deleted),
                    cx,
                );
            }
            cx.refresh_windows();
        },
    );
}

fn close_cleanup() {
    with(|s| {
        if !s.cleaning
            && let Some(modal) = s.modal.as_mut()
        {
            modal.close();
        }
    });
}

/// The sync banner: the alert, the title and message, Retry and Clean up
/// (on the own profile with Hydra Cloud and something pending or failed).
pub fn banner(me: bool, subscribed: bool, window: &mut Window) -> Option<AnyElement> {
    let (status, retrying, loading, cleaning) =
        with(|s| (s.status.clone(), s.retrying, s.loading_details, s.cleaning));
    if !(me && subscribed && status.total() > 0) {
        return None;
    }
    let message = logic::message(&status);
    let text: SharedString = match message.count {
        Some(count) => ts_count(message.key, count).into(),
        None => ts(message.key),
    };
    let busy = retrying || loading;
    let _ = cleaning;
    let retry_button = (status.pending > 0).then(|| {
        let b = button("souvenir-sync-retry", ButtonTheme::Outline).disabled(busy);
        // profile-content-souvenir-sync-spin: 1s linear infinite
        let b = if retrying {
            window.request_animation_frame();
            let turn = (app::now_ms() as f32 / 1000.0).fract() * std::f32::consts::TAU;
            b.glyph_rotated("sync-14", 14., turn)
        } else {
            b.glyph("sync-14", 14.)
        };
        b.label(ts("retry_souvenir_sync"))
            .on_click(|_, _, cx| retry(cx))
    });
    Some(
        div()
            .px(px(17.))
            .py(px(13.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(white(0.04))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                svg()
                    .path(icon("alert"))
                    .size(px(20.))
                    .flex_none()
                    .text_color(hex(theme::MUTED)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(ts(message.title_key)),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(text),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .children(retry_button)
                    .child(
                        button("souvenir-sync-cleanup", ButtonTheme::Outline)
                            .glyph("trash", 14.)
                            .label(ts("clean_up_souvenir_sync"))
                            .disabled(busy)
                            .on_click(|_, _, cx| open_cleanup(cx)),
                    ),
            )
            .into_any_element(),
    )
}

// ---- Big Picture's profile (core, additive) -------------------------------------------

/// What Big Picture's profile draws for the sync status and the cleanup
/// modal: this service's state.
pub(crate) struct BpSync {
    pub status: SyncStatus,
    pub retrying: bool,
    pub loading_details: bool,
    pub cleaning: bool,
    /// the cleanup modal is open (not closing)
    pub cleanup_open: bool,
    pub items: usize,
}

pub(crate) fn bp_state() -> BpSync {
    with(|s| BpSync {
        status: s.status.clone(),
        retrying: s.retrying,
        loading_details: s.loading_details,
        cleaning: s.cleaning,
        cleanup_open: s.modal.as_ref().is_some_and(|m| !m.closing),
        items: s.items.len(),
    })
}

/// The cleanup list's previews (shared with the main window's modal).
pub(crate) fn bp_rows() -> Vec<AnyElement> {
    with(|s| s.items.iter().map(|item| row(item, &s.images)).collect())
}

/// The cleanup list's item ids (the game key and the screenshot path).
pub(crate) fn bp_row_keys() -> Vec<String> {
    with(|s| {
        s.items
            .iter()
            .map(|item| format!("{}:{}", item.game_key, item.screenshot_path))
            .collect()
    })
}

/// Retry, open the cleanup, clean up and close the modal, for Big
/// Picture.
pub(crate) fn bp_retry(cx: &mut App) {
    retry(cx)
}

pub(crate) fn bp_open_cleanup(cx: &mut App) {
    open_cleanup(cx)
}

pub(crate) fn bp_confirm_cleanup(cx: &mut App) {
    confirm_cleanup(cx)
}

pub(crate) fn bp_close_cleanup() {
    close_cleanup()
}

// ---- the cleanup modal -----------------------------------------------------------------

pub struct Cleanup {
    focus: FocusHandle,
    list: gpui::ScrollHandle,
}

struct CleanupGlobal(Entity<Cleanup>);

impl Global for CleanupGlobal {}

pub fn entity(cx: &App) -> Option<Entity<Cleanup>> {
    cx.try_global::<CleanupGlobal>().map(|g| g.0.clone())
}

/// The preview's box: the picture, or the fallback glyph.
fn preview_box(
    image: Option<&Option<Arc<RenderImage>>>,
    size: f32,
    fallback: &'static str,
    fallback_size: f32,
) -> AnyElement {
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .bg(white(0.04))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            Some(Some(image)) => {
                d.child(crate::components::cover::cover_rounded(image.clone(), 4.0))
            }
            Some(None) | None => d.child(
                svg()
                    .path(icon(fallback))
                    .size(px(fallback_size))
                    .text_color(hex(theme::BODY)),
            ),
        })
        .into_any_element()
}

/// souvenir-sync-preview: the screenshot, the game, the achievements, the error.
fn row(item: &SyncItem, images: &HashMap<String, Option<Arc<RenderImage>>>) -> AnyElement {
    let shot = images.get(&format!("local:{}", item.screenshot_path));
    let screenshot = div()
        .w(px(184.))
        .h(px(103.5))
        .flex_none()
        .rounded(px(4.))
        .bg(theme::black(0.25))
        .overflow_hidden()
        .map(|d| match shot {
            Some(Some(image)) => d.child(
                img(image.clone())
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(gpui::ObjectFit::Contain),
            ),
            // the image failed: "screenshot unavailable"
            Some(None) => d
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .child(
                    svg()
                        .path(icon("image-24"))
                        .size(px(28.))
                        .text_color(hex(theme::BODY)),
                )
                .child(
                    div()
                        .text_center()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(ts("souvenir_sync_screenshot_unavailable")),
                ),
            None => d,
        });
    let error = logic::error_translation_keys(
        &item.last_error_code.clone().into_iter().collect::<Vec<_>>(),
    )
    .first()
    .map(|key| ts(key));
    div()
        .p(px(13.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(white(0.03))
        .flex()
        .gap(px(16.))
        .child(screenshot)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(preview_box(
                            item.game_icon_url.as_ref().and_then(|u| images.get(u)),
                            32.,
                            "device-desktop",
                            20.,
                        ))
                        .child(
                            div()
                                .min_w_0()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::MUTED))
                                .child(
                                    item.game_title
                                        .clone()
                                        .map(SharedString::from)
                                        .unwrap_or_else(|| ts("souvenir_sync_unknown_game")),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .children(item.achievements.iter().map(|(name, icon_url)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(preview_box(
                                    icon_url.as_ref().and_then(|u| images.get(u)),
                                    24.,
                                    "trophy",
                                    16.,
                                ))
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_size(px(13.))
                                        .text_color(hex(theme::MUTED))
                                        .child(name.clone()),
                                )
                        })),
                )
                .children(error.map(|e| {
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(theme::with_alpha(hex(theme::MUTED), 0.8))
                        .child(e)
                })),
        )
        .into_any_element()
}

impl Render for Cleanup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let view = with(|s| {
            if s.modal.as_ref().is_some_and(|m| m.done(now)) {
                // the modal is gone: its rows and previews too
                s.modal = None;
                s.items.clear();
                s.images.clear();
            }
            s.modal.as_ref().map(|m| {
                (
                    ModalAnim {
                        card: m.card.clone(),
                        backdrop: m.backdrop.clone(),
                        closing: m.closing,
                        scroll: m.scroll.clone(),
                    },
                    s.items.clone(),
                    s.images.clone(),
                    s.cleaning,
                )
            })
        });
        let Some((anim, items, images, cleaning)) = view else {
            return div().into_any_element();
        };
        if anim.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.contains_focused(window, cx) && !anim.closing {
            window.focus(&self.focus, cx);
        }
        let count = items.len() as u32;
        // __souvenirs-cleanup-list: max-height min(420px, 50vh), gap 8
        let limit = 420f32.min(f32::from(window.viewport_size().height) * 0.5);
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .text_color(hex(theme::MUTED))
                    .child(ts_count("souvenir_sync_cleanup_warning", count)),
            )
            .child(
                div()
                    .id("souvenir-sync-cleanup-list")
                    .max_h(px(limit))
                    .overflow_y_scroll()
                    .track_scroll(&self.list)
                    .pr(px(9.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(items.iter().map(|item| row(item, &images))),
            )
            // __souvenirs-cleanup-actions (align-self: flex-end, gap 8)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("souvenir-sync-cleanup-cancel", ButtonTheme::Outline)
                            .label(ts("souvenir_sync_cleanup_cancel"))
                            .disabled(cleaning)
                            .on_click(|_, _, cx| {
                                close_cleanup();
                                cx.refresh_windows();
                            }),
                    )
                    .child(
                        button("souvenir-sync-cleanup-confirm", ButtonTheme::Danger)
                            .glyph("trash", 14.)
                            .label(ts("souvenir_sync_cleanup_confirm"))
                            .disabled(cleaning)
                            .on_click(|_, _, cx| confirm_cleanup(cx)),
                    ),
            )
            .into_any_element();
        let frame = modal_frame(
            "souvenir-sync-cleanup",
            ModalSpec {
                title: ts("souvenir_sync_cleanup_title"),
                description: None,
                large: true,
                no_padding: false,
                count: None,
            },
            &anim,
            now,
            body,
            |_, cx| {
                close_cleanup();
                cx.refresh_windows();
            },
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    close_cleanup();
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(frame)
            .into_any_element()
    }
}

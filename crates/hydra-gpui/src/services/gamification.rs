//! Gamification state outside the Missions tab: the signed-in user's
//! progress (GET /profile/progress when signed in with the GAMIFICATION
//! flag, again every 8 hours), reward answers merged into it, the
//! GAMIFICATION_SHOP flag, and the level-up watcher that opens the overlay
//! when the level goes above the last one seen on this device. The progress loads again 2s after a
//! synced game session; every playtime sync is passed on as a
//! `GameSynced` event (the Missions tab refreshes on it).

use std::cell::RefCell;
use std::time::Duration;

use gpui::{App, AppContext, Context, Entity, Global, Task};
use hydra_core::api::{ApiError, Options};
use hydra_core::gamification::{self as logic, Missions, Progress};
use serde_json::Value;

use crate::{app, ui_thread};

/// The shop's feature flag.
pub const SHOP_FEATURE: &str = "GAMIFICATION_SHOP";
const PROGRESS_REFRESH_INTERVAL: Duration = Duration::from_secs(8 * 60 * 60);
const LAST_LEVEL_STORAGE_PREFIX: &str = "hydra:gamification:last-level:";
const SHOW_DELAY: Duration = Duration::from_millis(900);
const SESSION_SYNC_REFRESH_DELAY: Duration = Duration::from_millis(2000);

/// A game session or playtime sync, as the app hears it.
pub use hydra_launch::watcher::Synced as GameSynced;

pub struct Gamification {
    /// whose progress (the signed-in user when it loaded)
    user: Option<String>,
    interval: Option<Task<()>>,
    /// the level-up watcher's deferred write (replaced, so cancelled, by
    /// the next change)
    watcher: Option<Task<()>>,
    watched: Option<(String, i64)>,
    /// the progress refresh after a synced session (each sync restarts it)
    session_refresh: Option<Task<()>>,
    /// the progress loads started so far (only the latest may apply)
    refresh_seq: u64,
    /// the balance changes applied so far (a load that started before one
    /// carries an older balance)
    balance_epoch: u64,
}

impl gpui::EventEmitter<GameSynced> for Gamification {}

struct GamificationGlobal(Entity<Gamification>);

impl Global for GamificationGlobal {}

thread_local! {
    /// The signed-in user's progress.
    static PROGRESS: RefCell<Option<Progress>> = const { RefCell::new(None) };
    /// The missions (the Missions tab's and the shop's).
    static MISSIONS: RefCell<Option<Missions>> = const { RefCell::new(None) };
}

/// The last missions loaded.
pub fn missions() -> Option<Missions> {
    MISSIONS.with(|m| m.borrow().clone())
}

pub fn set_missions(missions: Missions) {
    MISSIONS.with(|m| *m.borrow_mut() = Some(missions));
}

/// GET /profile/missions into the shared state; `done` hears whether it
/// loaded.
pub fn refresh_missions(done: impl FnOnce(bool, &mut App) + Send + 'static) {
    ui_thread::spawn(
        "gamification-missions",
        move || call("get", "/profile/missions".into()),
        move |result, cx| {
            let loaded = match result.map(serde_json::from_value::<Missions>) {
                Ok(Ok(missions)) => {
                    set_missions(missions);
                    true
                }
                Ok(Err(error)) => {
                    log::error!("Failed to load missions: {error}");
                    false
                }
                Err(error) => {
                    log::error!("Failed to load missions: {error}");
                    false
                }
            };
            done(loaded, cx);
        },
    );
}

/// The GAMIFICATION flag is on (or the dev mock).
pub fn enabled() -> bool {
    logic::mocked() || crate::services::features::enabled(logic::FEATURE)
}

/// Both flags are on (`HYDRA_GAMIFICATION_MOCK_SHOP=1` with the mock).
pub fn shop_enabled() -> bool {
    let mock_shop = logic::mocked()
        && std::env::var_os("HYDRA_GAMIFICATION_MOCK_SHOP").is_some_and(|v| v == "1");
    enabled() && (mock_shop || crate::services::features::enabled(SHOP_FEATURE))
}

/// The signed-in user's progress, if loaded.
pub fn progress() -> Option<Progress> {
    PROGRESS.with(|p| p.borrow().clone())
}

pub fn entity(cx: &App) -> Option<Entity<Gamification>> {
    cx.try_global::<GamificationGlobal>().map(|g| g.0.clone())
}

fn signed_in_user() -> Option<String> {
    app::user_details()
        .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.is_empty())
}

/// The API's answer, or the dev mock's (never the API).
pub fn call(method: &'static str, path: String) -> Result<Value, ApiError> {
    if logic::mocked() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        return logic::mock_answer(method, &path, now).ok_or(ApiError::Status {
            status: 404,
            body: None,
        });
    }
    let api = app::api();
    match method {
        "post" => api.post(&path, &Value::Null, Options::default()),
        _ => api.get(&path, &[], Options::default()),
    }
}

/// The progress follows the signed-in user and the flag (checked again
/// once /features answers).
pub fn install(cx: &mut App) {
    let entity = cx.new(|cx: &mut Context<Gamification>| {
        cx.observe(&app::session(cx), |state, _, cx| state.sync(cx))
            .detach();
        Gamification {
            user: None,
            interval: None,
            watcher: None,
            watched: None,
            session_refresh: None,
            refresh_seq: 0,
            balance_epoch: 0,
        }
    });
    cx.set_global(GamificationGlobal(entity.clone()));
    // HYDRA_DEV_GAME_SYNCED=<seconds>: a session sync that many seconds
    // after start (dev; nothing is uploaded)
    if let Some(seconds) = std::env::var("HYDRA_DEV_GAME_SYNCED")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_secs(seconds))
                .await;
            log::info!("HYDRA_DEV_GAME_SYNCED: a pretend session sync");
            hydra_launch::watcher::notify_synced(GameSynced::Session);
        })
        .detach();
    }
    // the playtime syncs come from the watcher's worker threads
    hydra_launch::watcher::on_synced(|kind| {
        ui_thread::invoke(move |cx| {
            if let Some(entity) = self::entity(cx) {
                entity.update(cx, |state, cx| state.on_synced(kind, cx));
            }
        });
    });
    entity.update(cx, |state, cx| state.sync(cx));
    // the flag may only arrive with GET /features
    let weak = entity.downgrade();
    cx.spawn(async move |cx| {
        for _ in 0..60 {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if crate::services::features::loaded() {
                let _ = weak.update(cx, |state, cx| state.sync(cx));
                return;
            }
        }
    })
    .detach();
}

impl Gamification {
    /// A session sync refreshes the progress 2s later (signed in with the
    /// flag); every sync is passed on.
    fn on_synced(&mut self, kind: GameSynced, cx: &mut Context<Self>) {
        cx.emit(kind);
        if kind != GameSynced::Session || self.user.is_none() {
            return;
        }
        self.session_refresh = Some(cx.spawn(async move |state, cx| {
            cx.background_executor()
                .timer(SESSION_SYNC_REFRESH_DELAY)
                .await;
            let _ = state.update(cx, |state, cx| {
                if state.user.is_some() {
                    log::info!("Refreshing the gamification progress after a synced session");
                    state.load_progress(cx);
                }
            });
        }));
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let user = signed_in_user().filter(|_| enabled());
        if user == self.user && (user.is_none() || self.interval.is_some()) {
            return;
        }
        self.user = user.clone();
        if user.is_none() {
            // signed out: no progress
            self.interval = None;
            self.session_refresh = None;
            PROGRESS.with(|p| *p.borrow_mut() = None);
            cx.notify();
            return;
        }
        self.load_progress(cx);
        self.interval = Some(cx.spawn(async move |state, cx| {
            loop {
                cx.background_executor()
                    .timer(PROGRESS_REFRESH_INTERVAL)
                    .await;
                if state
                    .update(cx, |state, cx| state.load_progress(cx))
                    .is_err()
                {
                    return;
                }
            }
        }));
    }

    fn load_progress(&mut self, cx: &mut Context<Self>) {
        self.refresh_seq += 1;
        let seq = self.refresh_seq;
        let epoch = self.balance_epoch;
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "gamification-progress",
            move || call("get", "/profile/progress".into()),
            move |result, cx| match result.map(serde_json::from_value::<Progress>) {
                Ok(Ok(progress)) => {
                    let _ = weak.update(cx, |state, cx| {
                        if state.refresh_seq != seq {
                            return;
                        }
                        if state.balance_epoch != epoch {
                            state.load_progress(cx);
                            return;
                        }
                        state.set(Some(progress), cx);
                    });
                }
                Ok(Err(error)) => log::error!("Failed to load gamification progress: {error}"),
                Err(error) => log::error!("Failed to load gamification progress: {error}"),
            },
        );
    }

    fn set(&mut self, progress: Option<Progress>, cx: &mut Context<Self>) {
        PROGRESS.with(|p| *p.borrow_mut() = progress);
        self.watch_level(cx);
        cx.notify();
    }

    /// The level above the last one stored opens the overlay 900ms later;
    /// the first run only stores it.
    fn watch_level(&mut self, cx: &mut Context<Self>) {
        let (Some(user), Some(level)) = (signed_in_user(), progress().map(|p| p.level)) else {
            return;
        };
        if self.watched.as_ref() == Some(&(user.clone(), level)) {
            return;
        }
        self.watched = Some((user.clone(), level));
        let key = format!("{LAST_LEVEL_STORAGE_PREFIX}{user}");
        let last = app::storage_get(&key).and_then(|v| v.trim().parse::<f64>().ok());
        let show = last.is_some_and(|last| level as f64 > last);
        let delay = if show { SHOW_DELAY } else { Duration::ZERO };
        self.watcher = Some(cx.spawn(async move |_, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let _ = cx.update(|cx| {
                app::storage_set(&key, &level.to_string());
                if show {
                    crate::components::gamification::level_up::show(level, cx);
                }
            });
        }));
    }
}

/// Load the progress again (with the flag on).
pub fn refresh(cx: &mut App) {
    if !enabled() {
        return;
    }
    if let Some(entity) = entity(cx) {
        entity.update(cx, |state, cx| state.load_progress(cx));
    }
}

/// A claim's or swap's answer merged into the progress.
pub fn apply_reward(reward: &Value, cx: &mut App) {
    let Some(entity) = entity(cx) else {
        return;
    };
    let Some(mut progress) = progress() else {
        return;
    };
    let field = |k: &str| reward.get(k).and_then(Value::as_i64);
    progress.level = field("level").unwrap_or(progress.level);
    progress.xp = field("xp").unwrap_or(progress.xp);
    if reward.get("xpToNextLevel").is_some() {
        progress.xp_to_next_level = field("xpToNextLevel");
    }
    progress.coins = field("coins").unwrap_or(progress.coins);
    entity.update(cx, |state, cx| {
        state.balance_epoch += 1;
        state.set(Some(progress), cx);
    });
}

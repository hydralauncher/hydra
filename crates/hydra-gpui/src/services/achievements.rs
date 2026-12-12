//! The achievement watcher in the app (hydra_core::achievement_watcher):
//! started with the app, pre-searched when signed in, reset on sign-in and
//! sign-out. Unlocks go out as notifications with the achievement sound;
//! refreshed lists reach the game and achievements pages through the
//! `AchievementUpdates` entity.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Entity, Global};
use hydra_core::achievement_watcher::{Config, Events, SouvenirRequest, UnlockNotice, Watcher};
use hydra_core::achievements::Achievement;
use hydra_core::api::{ApiError, HydraApi};
use hydra_db::{Db, keys};
use hydra_media::wav;
use serde_json::Value;

use crate::{app, ui_thread};

static WATCHER: OnceLock<Arc<Watcher>> = OnceLock::new();

const UNLOCKED_CACHE_TTL: Duration = Duration::from_secs(30);

struct CachedUnlocked {
    achievements: Vec<Achievement>,
    expires: Instant,
    revision: (u64, u64),
    identity: (String, String),
}

static UNLOCKED_CACHE: LazyLock<Mutex<HashMap<String, CachedUnlocked>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static UNLOCKED_CACHE_EPOCH: AtomicU64 = AtomicU64::new(0);
static UNLOCKED_LOADS: LazyLock<Mutex<HashMap<String, Weak<Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static PRE_SEARCH_PENDING: AtomicBool = AtomicBool::new(false);
static SIGN_IN_UPLOADED: AtomicBool = AtomicBool::new(false);

/// The game each page shows ("game", "achievements"), so refreshes are only
/// fetched for games on screen.
static VIEWING: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());

static SOUND: &[u8] = include_bytes!("../../../../resources/achievement.wav");

/// The latest refreshed list.
#[derive(Default)]
pub struct AchievementUpdates {
    pub revision: u64,
    pub last: Option<(String, String, Vec<Achievement>)>,
}

struct UpdatesGlobal(Entity<AchievementUpdates>);

impl Global for UpdatesGlobal {}

pub fn updates(cx: &App) -> Option<Entity<AchievementUpdates>> {
    cx.try_global::<UpdatesGlobal>().map(|g| g.0.clone())
}

struct AppEvents;

impl Events for AppEvents {
    fn unlocked(&self, notice: UnlockNotice) {
        ui_thread::invoke(move |cx| publish_unlock(notice, cx));
    }

    fn combined(&self, games: usize, achievements: usize) {
        ui_thread::invoke(move |cx| {
            if !notifications_enabled() {
                return;
            }
            let os = move |_: &mut App| {
                super::notify::achievements_combined(achievements, games);
                play_sound();
            };
            // the custom window on Windows, else the OS notification
            if !crate::achievement_notification::publish_combined(
                games,
                achievements,
                Box::new(move |_, _, sound| {
                    super::notify::achievements_combined(achievements, games);
                    if sound {
                        play_sound();
                    }
                }),
                cx,
            ) {
                os(cx);
            }
        });
    }

    fn updated(&self, shop: &str, object_id: &str, list: Vec<Achievement>) {
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        ui_thread::invoke(move |cx| {
            if let Some(entity) = updates(cx) {
                entity.update(cx, |u, cx| {
                    u.revision += 1;
                    u.last = Some((shop, object_id, list));
                    cx.notify();
                });
            }
        });
    }

    fn wants_updates(&self, shop: &str, object_id: &str) -> bool {
        let key = keys::game(shop, object_id);
        VIEWING
            .lock()
            .map(|v| v.iter().any(|(_, k)| *k == key))
            .unwrap_or(true)
    }

    fn capture_souvenir(&self, request: SouvenirRequest, current: &dyn Fn() -> bool) -> bool {
        crate::souvenir_capture::capture(request, current)
    }

    fn souvenir_queued(&self) {
        hydra_core::souvenir_worker::trigger();
    }

    /// The unlocks in RPCS3's trophy files of a PS3 game.
    fn emulator_trophy_unlocks(
        &self,
        game: &Value,
    ) -> Vec<hydra_core::achievement_store::StoredUnlock> {
        hydra_emulators::rpcs3_trophies::read_unlocks(&app::db(), Some(&app::api()), game)
    }
}

fn notifications_enabled() -> bool {
    super::prefs::get()
        .get("achievementNotificationsEnabled")
        .and_then(Value::as_bool)
        != Some(false)
}

/// The unlock's custom card (achievement_notification: Linux's focused main
/// window, Windows' own window), else the OS notification.
fn publish_unlock(notice: UnlockNotice, cx: &mut App) {
    if notice.achievements.is_empty() || !notifications_enabled() {
        return;
    }
    let fallback_notice = notice.clone();
    if crate::achievement_notification::publish(
        &notice.achievements,
        Box::new(move |_, completed, sound| os_remaining(&fallback_notice, completed, sound)),
        cx,
    ) {
        return;
    }
    os_unlocked(&notice);
}

/// Publishes an unlock from another thread (the emulator sessions'
/// realtime unlocks).
pub fn publish_unlock_notice(notice: UnlockNotice) {
    ui_thread::invoke(move |cx| publish_unlock(notice, cx));
}

/// The OS notification, with the sound.
fn os_unlocked(notice: &UnlockNotice) {
    os_remaining(notice, 0, true);
}

fn os_remaining(notice: &UnlockNotice, completed: usize, sound: bool) {
    super::notify::achievement_unlocked(
        notice
            .achievements
            .iter()
            .skip(completed)
            .map(|a| (a.title.clone(), a.icon_url.clone()))
            .collect(),
        notice.unlocked_count,
        notice.total_count,
        notice.game_title.clone(),
        notice.game_icon.clone(),
    );
    if sound {
        play_sound();
    }
}

/// The achievement sound at the user's volume (HYDRA_MUTE=1: silent, for
/// scripted runs).
pub fn play_sound() {
    if std::env::var_os("HYDRA_MUTE").is_some() {
        log::info!(target: "achievements", "sound (muted)");
        return;
    }
    static CLIP: OnceLock<Option<Arc<wav::Clip>>> = OnceLock::new();
    let volume = super::prefs::get()
        .get("achievementSoundVolume")
        .and_then(Value::as_f64)
        .unwrap_or(0.15) as f32;
    // the active theme's achievement sound
    if let Some(path) = crate::custom_theme::achievement_sound() {
        static THEMED: std::sync::Mutex<Option<(PathBuf, hydra_media::sound::Sound)>> =
            std::sync::Mutex::new(None);
        let mut cached = THEMED.lock().unwrap_or_else(|e| e.into_inner());
        if cached.as_ref().is_none_or(|(p, _)| *p != path) {
            match hydra_media::sound::load(&path) {
                Ok(sound) => *cached = Some((path.clone(), sound)),
                Err(e) => log::warn!(target: "achievements", "theme sound {}: {e}", path.display()),
            }
        }
        if let Some((p, sound)) = cached.as_ref()
            && *p == path
        {
            hydra_media::sound::play(sound, volume);
            return;
        }
    }
    if let Some(clip) = CLIP.get_or_init(|| wav::decode_wav(SOUND).map(Arc::new)) {
        wav::play(clip.clone(), volume);
    }
}

/// Steam's install folder.
fn steam_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Valve\\Steam")
            .and_then(|k| k.get_value::<String, _>("SteamPath"))
            .ok()
            .map(PathBuf::from)
    }
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().map(|h| h.join("Library/Application Support/Steam"))
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let home = dirs::home_dir()?;
        let candidates = [
            home.join(".steam/steam"),
            home.join(".local/share/Steam"),
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
            home.join("snap/steam/common/.local/share/Steam"),
        ];
        candidates
            .iter()
            .find(|p| p.exists())
            .or(candidates.first())
            .cloned()
    }
}

pub fn init(cx: &mut App) {
    let entity = cx.new(|_| AchievementUpdates::default());
    cx.set_global(UpdatesGlobal(entity));
    let core = app::core();
    let config = Config::detect(steam_path());
    let signed_in = core.api.is_logged_in();
    let watcher = Watcher::new(
        core.api.clone(),
        core.db.clone(),
        config,
        Arc::new(AppEvents),
    );
    watcher.start(signed_in);
    // the emulator sessions' trophy watchers merge through it
    hydra_core::achievement_watcher::install(watcher.clone());
    let _ = WATCHER.set(watcher);
}

/// A page now shows this game (`page`: "game" or "achievements").
pub fn viewing(page: &'static str, shop: &str, object_id: &str) {
    if let Ok(mut viewing) = VIEWING.lock() {
        viewing.retain(|(p, _)| *p != page);
        viewing.push((page, keys::game(shop, object_id)));
    }
}

/// The game's achievements with the user's unlocks, synced, then cached
/// briefly (blocking: call it on a worker thread).
pub fn sync_and_get(
    api: &HydraApi,
    db: &Db,
    shop: &str,
    object_id: &str,
) -> Result<Vec<Achievement>, ApiError> {
    let key = keys::game(shop, object_id);
    let identity = cache_identity(db);
    if let Some(hit) = cached_unlocked(&key, shop, object_id, &identity) {
        return Ok(hit);
    }
    let gate = {
        let mut loads = UNLOCKED_LOADS.lock().unwrap_or_else(|e| e.into_inner());
        loads.retain(|_, gate| gate.strong_count() > 0);
        let entry = loads.entry(key.clone()).or_default();
        match entry.upgrade() {
            Some(gate) => gate,
            None => {
                let gate = Arc::new(Mutex::new(()));
                *entry = Arc::downgrade(&gate);
                gate
            }
        }
    };
    let _loading = gate.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = cached_unlocked(&key, shop, object_id, &identity) {
        return Ok(hit);
    }
    let memory = hydra_core::achievement_store::memory();
    let reset_generation = memory.reset_generation(shop, object_id);
    let epoch = UNLOCKED_CACHE_EPOCH.load(Ordering::SeqCst);
    let result = match WATCHER.get() {
        Some(watcher) => watcher.sync_and_get(shop, object_id),
        None => hydra_core::achievements::unlocked_achievements_with_revision(
            api, db, memory, shop, object_id, false,
        ),
    }?;
    let mut cache = UNLOCKED_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(revision) = result.revision
        && cache_identity(db) == identity
        && memory.reset_generation(shop, object_id) == reset_generation
        && memory.revision(shop, object_id) == revision
        && UNLOCKED_CACHE_EPOCH.load(Ordering::SeqCst) == epoch
    {
        cache.insert(
            key,
            CachedUnlocked {
                achievements: result.achievements.clone(),
                expires: Instant::now() + UNLOCKED_CACHE_TTL,
                revision,
                identity,
            },
        );
    }
    Ok(result.achievements)
}

fn cache_identity(db: &Db) -> (String, String) {
    let user = db
        .get::<Value>(keys::USER)
        .and_then(|user| user.get("id").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    (user, hydra_core::achievement_store::language(db))
}

fn cached_unlocked(
    key: &str,
    shop: &str,
    object_id: &str,
    identity: &(String, String),
) -> Option<Vec<Achievement>> {
    let mut cache = UNLOCKED_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    cache.retain(|_, entry| entry.expires > now);
    let entry = cache.get(key)?;
    let fresh = entry.identity == *identity
        && entry.revision == hydra_core::achievement_store::memory().revision(shop, object_id);
    if !fresh {
        cache.remove(key);
        return None;
    }
    Some(entry.achievements.clone())
}

pub fn clear_unlocked_cache() {
    UNLOCKED_CACHE_EPOCH.fetch_add(1, Ordering::SeqCst);
    UNLOCKED_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

/// A LaunchBox game's achievements with a RetroAchievements key saved:
/// RetroAchievements' list, else [`sync_and_get`] when RetroAchievements has
/// no mapping for it; a failure is an empty list. Blocking: call it on a
/// worker thread.
pub fn retro_achievements(
    api: &HydraApi,
    db: &Db,
    shop: &str,
    object_id: &str,
    ra_game_id: Option<i64>,
) -> Vec<Achievement> {
    use hydra_emulators::ra_sync;
    let http = ra_sync::client();
    let result = ra_sync::sync(api, db, &http, shop, object_id, ra_game_id);
    if result.status == ra_sync::Status::NoMapping {
        return sync_and_get(api, db, shop, object_id).unwrap_or_default();
    }
    result.achievements
}

/// The game page and the achievements page use RetroAchievements' list
/// (signed in, a LaunchBox game, a Web API key saved).
pub fn uses_retro_achievements(api: &HydraApi, shop: &str) -> bool {
    shop == "launchbox" && api.is_logged_in() && crate::components::ra_connect::connected()
}

/// A library scan's follow-ups (blocking: the scan's worker): each game
/// whose executable it found gets the automatic cloud save sync
/// ("environment-changed"), then the watcher's batch run for the linked and
/// added games, with one combined notification.
pub fn after_scan(linked: &[hydra_core::scan::FoundGame], added: &[hydra_core::scan::FoundGame]) {
    for game in linked {
        super::cloud_saves::sync_environment_changed(&game.shop, &game.object_id);
    }
    let ids = |games: &[hydra_core::scan::FoundGame]| -> Vec<(String, String)> {
        games
            .iter()
            .map(|g| (g.shop.clone(), g.object_id.clone()))
            .collect()
    };
    if let Some(watcher) = WATCHER.get() {
        watcher.run_scan_batch(&ids(linked), &ids(added));
    }
}

/// The game's first sync with the server, if it hasn't had one (blocking),
/// e.g. before comparing with another user.
pub fn first_sync(shop: &str, object_id: &str) {
    if let Some(watcher) = WATCHER.get()
        && let Err(error) = watcher.first_sync_if_needed(shop, object_id)
    {
        log::error!(target: "achievements", "first sync {shop} {object_id}: {error}");
    }
}

/// Merges unlocks an emulator saved or logged (the trophy watchers),
/// blocking: Err before the watcher started.
pub fn merge_unlocks(
    shop: &str,
    object_id: &str,
    unlocks: Vec<hydra_core::achievement_store::StoredUnlock>,
    publish: bool,
    options: hydra_core::achievement_watcher::MergeOptions,
) -> Result<usize, String> {
    let watcher = WATCHER
        .get()
        .ok_or("the achievement watcher isn't running")?;
    watcher
        .merge_unlocks(shop, object_id, unlocks, publish, options)
        .map_err(|e| e.to_string())
}

/// The game's achievement files, for an achievements reset (any thread):
/// None before the watcher started.
pub fn reset_files(
    shop: &str,
    object_id: &str,
) -> Option<Vec<hydra_core::achievement_files::AchievementFile>> {
    WATCHER.get().map(|w| w.reset_files(shop, object_id))
}

/// The watcher forgets these achievement files (any thread).
pub fn forget_files(game_key: &str, paths: &[std::path::PathBuf]) {
    if let Some(watcher) = WATCHER.get() {
        watcher.forget_files(game_key, paths);
    }
}

pub fn reset_game(
    shop: &str,
    object_id: &str,
    remote: impl FnOnce() -> Result<(), ApiError>,
) -> Result<(), ApiError> {
    let result = match WATCHER.get() {
        Some(watcher) => watcher.reset_game(shop, object_id, remote),
        None => remote().map(|()| {
            hydra_core::achievement_store::memory().reset_unlocked(shop, object_id);
        }),
    };
    clear_unlocked_cache();
    result
}

/// Reconciles the achievement memory with the grouped souvenir worker's PUT
/// (any thread): the answer merged into memory, the pages refreshed.
pub fn reconcile(response: &Value, generation: Option<u64>) {
    if let Some(watcher) = WATCHER.get() {
        watcher.reconcile_response(response, generation);
    }
}

/// Sign-in: forget the last account's merges.
pub fn on_signed_in() {
    clear_unlocked_cache();
    if let Some(watcher) = WATCHER.get() {
        watcher.reset_session();
        SIGN_IN_UPLOADED.store(false, Ordering::SeqCst);
        PRE_SEARCH_PENDING.store(true, Ordering::SeqCst);
    }
}

/// Sign-out: forget what the account merged.
pub fn on_signed_out() {
    clear_unlocked_cache();
    PRE_SEARCH_PENDING.store(false, Ordering::SeqCst);
    SIGN_IN_UPLOADED.store(false, Ordering::SeqCst);
    if let Some(watcher) = WATCHER.get() {
        watcher.reset_session();
    }
}

pub fn after_sign_in_upload() {
    SIGN_IN_UPLOADED.store(true, Ordering::SeqCst);
}

pub fn after_library_sync() {
    clear_unlocked_cache();
    if SIGN_IN_UPLOADED.load(Ordering::SeqCst)
        && PRE_SEARCH_PENDING.swap(false, Ordering::SeqCst)
        && let Some(watcher) = WATCHER.get()
    {
        let watcher = watcher.clone();
        std::thread::spawn(move || watcher.pre_search());
    }
}

/// A game was opened: its achievement files are synced in the background.
pub fn on_game_opened(game_id: &str) {
    let Some(watcher) = WATCHER.get().cloned() else {
        return;
    };
    let Some((shop, object_id)) = game_id.split_once(':') else {
        return;
    };
    if shop == "custom" {
        return;
    }
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    std::thread::spawn(move || {
        if let Err(error) = watcher.sync_game_files(&shop, &object_id) {
            log::error!(target: "achievements", "sync on launch {shop} {object_id}: {error}");
        }
    });
}

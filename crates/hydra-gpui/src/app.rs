//! What every screen shares: the local database, the Hydra API client, the
//! UI strings, the image loader and the signed-in user.
//!
//! It also loads the preferences and the signed-in user at startup. The UI
//! thread owns it (`thread_local!`). The thread-safe handles (`db()`,
//! `api()`, `loader()` and what reads the database through them:
//! `storage_*`, `preferences`, `user_details`) work on any thread; `core()`,
//! the UI strings (`tr*`, `i18n`), `scale()` and the library snapshot are
//! UI-thread only, so workers get those up front and come back through
//! `ui_thread::invoke`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock, RwLock};

use gpui::{App, AppContext, Context, Entity, Global, RenderImage, SharedString};
use hydra_core::api::{HydraApi, Options};
use hydra_db::{Db, keys};
use hydra_i18n::{Arg, I18n};
use hydra_media::images::Loader;
use serde_json::Value;

use crate::ui_thread;

pub struct Core {
    pub db: Arc<Db>,
    pub api: Arc<HydraApi>,
    pub(crate) i18n: RefCell<Rc<I18n>>,
    pub loader: Loader,
    /// `<userData>` of this app (`hydralauncher-native`, or `HYDRA_USER_DATA`).
    pub native_dir: PathBuf,
    /// The main window's scale factor (images decode at display size).
    pub scale: Cell<f32>,
}

thread_local! {
    static CORE: RefCell<Option<Rc<Core>>> = const { RefCell::new(None) };
}

/// The core's thread-safe handles, for any thread. Worker code reaches
/// `db()` / `api()` through helpers it shares with the UI thread (the Epic
/// artwork queue, the cloud save prefix resolver, a launch's prefix
/// preparation, the uninstall worker); with the handles in `CORE` only,
/// each of those panicked ("app core installed before the window opens")
/// and its work never finished.
struct Shared {
    db: Arc<Db>,
    api: Arc<HydraApi>,
    loader: Loader,
}

static SHARED: RwLock<Option<Shared>> = RwLock::new(None);
static UI_THREAD: OnceLock<std::thread::ThreadId> = OnceLock::new();

pub fn install(core: Core) {
    let _ = UI_THREAD.set(std::thread::current().id());
    *SHARED.write().unwrap_or_else(|e| e.into_inner()) = Some(Shared {
        db: core.db.clone(),
        api: core.api.clone(),
        loader: core.loader.clone(),
    });
    CORE.with(|c| *c.borrow_mut() = Some(Rc::new(core)));
}

pub fn core() -> Rc<Core> {
    CORE.with(|c| {
        c.borrow().as_ref().cloned().unwrap_or_else(|| {
            let thread = std::thread::current();
            if UI_THREAD.get().is_some_and(|ui| *ui != thread.id()) {
                panic!(
                    "app::core() on the worker thread '{}': only db(), api() and loader() \
                     work off the UI thread",
                    thread.name().unwrap_or("unnamed")
                );
            }
            panic!("app core installed before the window opens")
        })
    })
}

/// App exit: drop the HTTP clients while every thread still runs. Dropped
/// later, from thread-local destructors, their runtime threads are already
/// gone and the join panics.
pub fn shutdown() {
    let shared = SHARED.write().unwrap_or_else(|e| e.into_inner()).take();
    let core = CORE.with(|c| c.borrow_mut().take());
    drop(shared);
    drop(core);
}

fn shared<R>(f: impl FnOnce(&Shared) -> R) -> R {
    let shared = SHARED.read().unwrap_or_else(|e| e.into_inner());
    f(shared
        .as_ref()
        .expect("app core installed before the window opens"))
}

/// The local database (any thread).
pub fn db() -> Arc<Db> {
    shared(|s| s.db.clone())
}

/// The Hydra API client (any thread).
pub fn api() -> Arc<HydraApi> {
    shared(|s| s.api.clone())
}

/// The shared image loader (any thread).
pub fn loader() -> Loader {
    shared(|s| s.loader.clone())
}

/// Device pixels per CSS pixel on the main window.
pub fn scale() -> f32 {
    core().scale.get().max(1.0)
}

// ---- the library ---------------------------------------------------------

thread_local! {
    /// The grouped library, as the shell last loaded it.
    static LIBRARY: RefCell<Rc<Vec<hydra_core::library::Presentation>>> =
        RefCell::new(Rc::new(Vec::new()));
}

pub fn set_library(groups: Rc<Vec<hydra_core::library::Presentation>>) {
    LIBRARY.with(|l| *l.borrow_mut() = groups);
    // the tray's recently played games
    crate::services::tray::refresh();
}

pub fn drop_library(snapshots: [Rc<Vec<hydra_core::library::Presentation>>; 2]) {
    let old: Vec<_> = snapshots
        .into_iter()
        .filter_map(|snapshot| Rc::try_unwrap(snapshot).ok())
        .collect();
    let _ = std::thread::Builder::new()
        .name("library-drop".into())
        .spawn(move || drop(old));
}

/// The library group owning `shop:objectId` (its own member, else the one
/// group with that catalogue identity).
pub fn find_library_game(shop: &str, object_id: &str) -> Option<hydra_core::library::Presentation> {
    let library = library();
    let key = format!("{shop}:{object_id}");
    if let Some(owned) = library
        .iter()
        .find(|g| g.members.iter().any(|m| m.identity_key() == key))
    {
        return Some(owned.clone());
    }
    let matching: Vec<&hydra_core::library::Presentation> = library
        .iter()
        .filter(|g| g.catalogue_shop == shop && g.catalogue_object_id == object_id)
        .collect();
    (matching.len() == 1).then(|| matching[0].clone())
}

pub fn library() -> Rc<Vec<hydra_core::library::Presentation>> {
    LIBRARY.with(|l| l.borrow().clone())
}

/// `shop:objectId` of every game in the library (members of each group),
/// built once per library snapshot (the catalogue asks every frame).
pub fn library_keys() -> Rc<std::collections::HashSet<String>> {
    type Keys = (
        std::rc::Weak<Vec<hydra_core::library::Presentation>>,
        Rc<std::collections::HashSet<String>>,
    );
    thread_local! {
        static KEYS: RefCell<Option<Keys>> = const { RefCell::new(None) };
    }
    let library = library();
    KEYS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((known, keys)) = cache.as_ref()
            && std::ptr::eq(known.as_ptr(), Rc::as_ptr(&library))
        {
            return keys.clone();
        }
        let keys: Rc<std::collections::HashSet<String>> = Rc::new(
            library
                .iter()
                .flat_map(|g| g.members.iter().map(|m| m.identity_key()))
                .collect(),
        );
        *cache = Some((Rc::downgrade(&library), keys.clone()));
        keys
    })
}

// ---- UI strings ----------------------------------------------------------

pub fn i18n() -> Rc<I18n> {
    core().i18n.borrow().clone()
}

pub fn tr(key: &str) -> SharedString {
    i18n().t(key).into()
}

/// `tr`, or `default` when the key has no string.
pub fn tr_or(key: &str, default: &str) -> SharedString {
    i18n().t_or(key, default).into()
}

pub fn tr_with(key: &str, args: &[(&str, Arg)]) -> SharedString {
    i18n().t_with(key, args).into()
}

/// `tr` as a String.
pub fn tr_string(key: &str) -> String {
    i18n().t(key)
}

pub fn tr_with_string(key: &str, args: &[(&str, Arg)]) -> String {
    i18n().t_with(key, args)
}

pub fn tr_count(key: &str, count: f64, args: &[(&str, Arg)]) -> SharedString {
    i18n().t_count(key, count, args).into()
}

/// A string with a `<0>…</0>` tag, split at the tag: `part` 0 is before
/// it, 1 inside, 2 after.
pub fn trans_part(text: &str, part: usize) -> String {
    let (before, rest) = text.split_once("<0>").unwrap_or((text, ""));
    let (inside, after) = rest.split_once("</0>").unwrap_or((rest, ""));
    let piece = [before, inside, after]
        .get(part)
        .copied()
        .unwrap_or_default();
    keep_edge_spaces(piece)
}

/// A name as HTML draws it (`white-space: normal`): runs of ASCII
/// whitespace are one space and the ends are trimmed ("s   pe  ct" reads
/// "s pe ct"). GPUI draws a string as it is. No-break and other Unicode
/// spaces stay, as in CSS. For display only: fields and searches keep the
/// raw name.
pub fn collapse_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_ascii_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// A piece of a sentence drawn as its own text element, next to the others
/// ("go to the " + "Settings"). Parley leaves a line's trailing whitespace
/// out of its measured width, no-break spaces included (parley 0.11
/// layout/line_break.rs, `has_trailing_whitespace` is `char::is_whitespace`),
/// so the next element drew over the space ("theSettings"). Edge spaces
/// become no-break spaces, and a word joiner (U+2060: no width, no glyph,
/// not whitespace) after the last one keeps it in the width.
pub fn keep_edge_spaces(piece: &str) -> String {
    let lead = piece.len() - piece.trim_start_matches(' ').len();
    let trail = piece.len() - piece.trim_end_matches(' ').len();
    if lead + trail >= piece.len() {
        let mut spaces = piece.replace(' ', "\u{a0}");
        if !spaces.is_empty() {
            spaces.push('\u{2060}');
        }
        return spaces;
    }
    format!(
        "{}{}{}{}",
        "\u{a0}".repeat(lead),
        &piece[lead..piece.len() - trail],
        "\u{a0}".repeat(trail),
        if trail > 0 { "\u{2060}" } else { "" }
    )
}

/// Change the UI language: swap the strings and redraw every window.
pub fn set_language(code: &str, cx: &mut App) {
    *core().i18n.borrow_mut() = Rc::new(I18n::new(code));
    hydra_analytics::set_locale(i18n().resolved_language());
    // the tray's Open / Quit labels
    crate::services::tray::refresh();
    cx.refresh_windows();
}

/// The language Steam store data is fetched in.
pub fn shop_language() -> String {
    i18n().language().to_string()
}

/// `forced`, else the language in `userPreferences`, else the system
/// language.
pub fn startup_language(db: &Db, forced: Option<&str>) -> String {
    forced
        .map(str::to_string)
        .or_else(|| {
            db.get::<Value>(keys::USER_PREFERENCES).and_then(|p| {
                p.get("language")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
        })
        // the POSIX "C" locale (LANG=C.UTF-8 on minimal Linux setups) names
        // no language: English
        .or_else(|| {
            sys_locale::get_locale().filter(|l| {
                let base = l.split(['.', '@']).next().unwrap_or_default();
                !base.eq_ignore_ascii_case("c") && !base.eq_ignore_ascii_case("posix")
            })
        })
        .unwrap_or_else(|| "en".into())
}

// ---- localStorage and preferences ----------------------------------------

/// `localStorage` (the Electron app's, imported from an existing install),
/// kept in LevelDB.
pub fn storage_get(key: &str) -> Option<String> {
    db().get_in::<String>(keys::LOCAL_STORAGE, key)
}

pub fn storage_set(key: &str, value: &str) {
    let _ = db().put_in(keys::LOCAL_STORAGE, key, &value.to_string());
}

pub fn storage_remove(key: &str) {
    let _ = db().delete_in(keys::LOCAL_STORAGE, key);
}

/// The whole userPreferences object (empty when never saved).
pub fn preferences() -> Value {
    db().get::<Value>(keys::USER_PREFERENCES)
        .unwrap_or_else(|| Value::Object(Default::default()))
}

/// A boolean user preference, false when unset.
pub fn preference(key: &str) -> bool {
    preferences()
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

// ---- the signed-in user --------------------------------------------------

/// The session as the sidebar profile and the pages read it.
#[derive(Default)]
pub struct Session {
    pub loaded: bool,
    pub signed_in: bool,
    pub user_id: SharedString,
    pub display_name: SharedString,
    pub avatar: Option<Arc<RenderImage>>,
    /// The `profileImageUrl` that `avatar` is (empty when the user has none).
    pub avatar_url: SharedString,
    pub has_subscription: bool,
    pub unread_notifications: u32,
    pub friends_online: u32,
    pub unread_chat: u32,
    /// The running game's title and icon URL (under the profile name).
    pub running_game: Option<(SharedString, SharedString)>,
    /// The running game is a PlayStation / GameCube / Wii classic: its disc
    /// art (`customIconUrl`, else `iconUrl`; may be empty) for the sidebar disc.
    pub running_disc: Option<SharedString>,
    /// The raw `userDetails` (`/profile/me`).
    pub details: Option<Value>,
}

struct SessionGlobal(Entity<Session>);

impl Global for SessionGlobal {}

pub fn session(cx: &App) -> Entity<Session> {
    cx.global::<SessionGlobal>().0.clone()
}

/// The cached `userDetails` (localStorage), as [`patch_user_details`] keeps
/// it.
pub fn user_details() -> Option<Value> {
    storage_get("userDetails").and_then(|v| serde_json::from_str::<Value>(&v).ok())
}

/// Merge `patch` into the cached `userDetails`.
pub fn patch_user_details(patch: &serde_json::Map<String, Value>, cx: &mut App) {
    let mut user = user_details().unwrap_or_else(|| serde_json::json!({}));
    if let Some(map) = user.as_object_mut() {
        for (k, v) in patch {
            map.insert(k.clone(), v.clone());
        }
    }
    store_user(&user);
    apply_user(&user, cx);
}

/// Start the session: the cached `userDetails` first, then the user fetched
/// again (`/profile/me`).
pub fn start_session(cx: &mut App) {
    let entity = cx.new(|_| Session::default());
    cx.set_global(SessionGlobal(entity));
    api().set_on_sign_out(|| ui_thread::invoke(reload_user));
    if let Some(cached) = user_details() {
        apply_user(&cached, cx);
    }
    reload_user(cx);
}

/// After startup, a sign-in or a sign-out: fetch the user again, or clear
/// the session when signed out.
pub fn reload_user(cx: &mut App) {
    reload_user_then(cx, |_| {});
}

/// reload_user, then `done` once the fetched user is applied (not when the
/// fetch failed).
pub fn reload_user_then(cx: &mut App, done: impl FnOnce(&mut App) + 'static) {
    // what follows the sign-in state
    crate::screenshots::on_auth_changed();
    crate::services::epic::on_auth_maybe_changed();
    let api = api();
    if !api.is_logged_in() {
        hydra_analytics::set_user(None);
        // a session that ended on its own leaves it: the next user isn't them
        storage_remove("userDetails");
        session(cx).update(cx, |s, cx| {
            *s = Session {
                loaded: true,
                ..Session::default()
            };
            cx.notify();
        });
        return;
    }
    session(cx).update(cx, |s, cx| {
        if s.loaded && !s.signed_in {
            s.loaded = false;
            cx.notify();
        }
    });
    let generation = api.auth_generation();
    let current = api.clone();
    ui_thread::spawn_local(
        cx,
        move || {
            api.get(
                "/profile/me",
                &hydra_core::api::me_query(),
                Options::default(),
            )
        },
        move |me, cx| match me {
            _ if !current.is_generation_current(generation) => {}
            Ok(me) => {
                store_user(&me);
                crate::services::epic::on_auth_maybe_changed();
                apply_user(&me, cx);
                crate::souvenir_sync::on_user_refreshed(&me);
                done(cx);
            }
            Err(error) => {
                log::error!("profile/me: {error}");
                session(cx).update(cx, |s, cx| {
                    s.loaded = true;
                    cx.notify();
                });
            }
        },
    );
}

fn store_user(user: &Value) {
    storage_set("userDetails", &user.to_string());
    if let Err(error) = db().put(keys::USER, user) {
        log::error!("store user: {error}");
    }
}

fn apply_user(user: &Value, cx: &mut App) {
    let text = |key: &str| -> SharedString {
        user.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
            .into()
    };
    let name = text("displayName");
    let subscription_expires_at = user
        .get("subscription")
        .and_then(|s| s.get("expiresAt"))
        .and_then(Value::as_str)
        .and_then(hydra_core::library::parse_iso_millis);
    let subscription_active = subscription_expires_at.is_some_and(|expires| expires > now_ms());
    let avatar_url = text("profileImageUrl");
    // a cached user without a session is signed out (reload_user says so next)
    let id = text("id");
    if !name.is_empty() && !id.is_empty() && api().is_logged_in() {
        hydra_analytics::set_user(Some(&id));
    }
    let entity = session(cx);
    let cloud_started = {
        let session = entity.read(cx);
        subscription_active && session.loaded && !session.has_subscription
    };
    entity.update(cx, |s, cx| {
        s.loaded = true;
        s.signed_in = !name.is_empty();
        s.user_id = text("id");
        s.display_name = name;
        s.has_subscription = subscription_active;
        s.details = Some(user.clone());
        // another account, or a removed or changed picture: drop the old one
        // rather than show it until (or instead of) the new one
        if s.avatar_url != avatar_url {
            s.avatar = None;
            s.avatar_url = avatar_url.clone();
        }
        cx.notify();
    });
    if cloud_started {
        crate::services::custom_games::sync(cx);
    }
    if !avatar_url.is_empty() {
        let weak = entity.downgrade();
        let url = avatar_url.clone();
        crate::images::load_square(avatar_url.to_string(), 35, cx, move |image, cx| {
            if let Some(entity) = weak.upgrade() {
                entity.update(cx, |s, cx| {
                    // a late load for a picture the session has moved past
                    if s.avatar_url == url {
                        s.avatar = Some(image);
                        cx.notify();
                    }
                });
            }
        });
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// Notify `entity` from a worker thread.
pub fn notify_later<T: 'static>(entity: gpui::WeakEntity<T>) {
    ui_thread::invoke(move |cx| {
        if let Some(e) = entity.upgrade() {
            e.update(cx, |_, cx: &mut Context<T>| cx.notify());
        }
    });
}

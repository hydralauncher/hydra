//! The Steam sync in the app: the sync state the Steam card shows,
//! start/cancel, the persisted run id, the startup sync and the game page
//! sync. The run itself is `hydra_core::steam_sync_run::run` on a worker
//! thread; this module gives it the Hydra API, the `persist:steam` browser
//! profile (steam_browser.rs) and the local library.
//!
//! `HYDRA_STEAM_SYNC_DRY_RUN=1` prints every Hydra write (the run, the
//! snapshot chunks, the commit, the game PUTs) instead of sending it; reads
//! still go to the API and to Steam.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::cell::RefCell;
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use hydra_core::api::{HydraApi, Options};
use hydra_core::integrations::SteamSync;
use hydra_core::steam_store_rpc::StoreRequest;
use hydra_core::steam_sync::{self as steam, SteamError, SteamStoreSession};
use hydra_core::steam_sync_run::{
    self as run, CommunityPage, CommunitySession, Finished, HydraCalls, RunHooks, SteamAccess,
};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

/// Who started a sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Manual,
    Startup,
}

thread_local! {
    static STATE: RefCell<SteamSync> = RefCell::new(SteamSync::default());
    static STARTUP_ATTEMPTED: RefCell<bool> = const { RefCell::new(false) };
    /// The running sync's abort flag.
    static ABORT: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    /// The game page syncs in flight.
    static PAGE_SYNCS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

fn dry_run() -> bool {
    std::env::var_os("HYDRA_STEAM_SYNC_DRY_RUN").is_some_and(|v| !v.is_empty() && v != "0")
}

pub fn state() -> SteamSync {
    STATE.with(|s| s.borrow().clone())
}

/// The new state, and the Steam card follows.
fn set_state(next: SteamSync) {
    FULL_SYNC_RUNNING.store(next.is_syncing(), Ordering::SeqCst);
    STATE.with(|s| *s.borrow_mut() = next.clone());
    crate::ui_thread::invoke(crate::pages::settings::integrations::on_steam_sync_progress);
}

/// A state from the worker. The achievements loop only updates a running
/// sync.
fn apply_state(next: SteamSync, only_if_running: bool) {
    if only_if_running && !matches!(state(), SteamSync::Running { .. }) {
        return;
    }
    set_state(next);
}

/// After a new OpenID sign-in: a reconnect-required state goes.
pub fn clear_reconnect_required() {
    if state().requires_reconnect() {
        set_state(SteamSync::default());
    }
}

/// A run that is no longer PENDING on the server can't be resumed, so
/// forget its id.
pub fn reconcile_persisted_run(latest_sync_run_status: Option<&str>) {
    if latest_sync_run_status == Some("PENDING") {
        return;
    }
    {
        let db = crate::app::db();
        let _ = db.delete(keys::STEAM_SYNC_RUN);
    }
}

/// The Hydra API as the run uses it; a dry run prints the writes.
struct Hydra {
    api: Arc<HydraApi>,
    dry_run: bool,
}

impl Hydra {
    fn print(method: &str, path: &str, body: &Value) {
        let games = body.get("games").and_then(Value::as_array);
        let summary = match games {
            Some(games) => format!(
                " ({} games, {} achievements)",
                games.len(),
                games
                    .iter()
                    .map(|g| g
                        .get("achievements")
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len))
                    .sum::<usize>()
            ),
            None => String::new(),
        };
        let text = body.to_string();
        let shown: String = text.chars().take(600).collect();
        eprintln!(
            "[steam-sync] dry run: {method} {path}{summary} {shown}{}",
            if text.len() > shown.len() { "…" } else { "" }
        );
    }
}

impl HydraCalls for Hydra {
    fn get(&self, path: &str) -> Result<Value, SteamError> {
        self.api
            .get(path, &[], Options::default())
            .map_err(SteamError::from)
    }
    fn post(&self, path: &str, body: &Value) -> Result<Value, SteamError> {
        if self.dry_run {
            Self::print("POST", path, body);
            return Ok(if path.ends_with("/sync") {
                json!({ "syncRunId": "dry-run" })
            } else {
                Value::Null
            });
        }
        self.api
            .post(path, body, Options::default())
            .map_err(SteamError::from)
    }
    fn put(&self, path: &str, body: &Value) -> Result<Value, SteamError> {
        if self.dry_run {
            Self::print("PUT", path, body);
            return Ok(Value::Null);
        }
        self.api
            .put(path, body, Options::default())
            .map_err(SteamError::from)
    }
    fn delete(&self, path: &str) -> Result<Value, SteamError> {
        if self.dry_run {
            Self::print("DELETE", path, &Value::Null);
            return Ok(Value::Null);
        }
        self.api
            .delete(path, Options::default())
            .map_err(SteamError::from)
    }
}

/// Steam through the `persist:steam` profile and two HTTP clients: the
/// Web API one (`fetch`) and the Community one with the session cookies
/// (IPv4, 5 redirects, a Chrome user agent).
struct Steam {
    aborted: Arc<AtomicBool>,
    store_page: Mutex<Option<super::steam_browser::ReusablePage>>,
}

impl Steam {
    fn new(aborted: Arc<AtomicBool>) -> Self {
        Self {
            aborted,
            store_page: Mutex::new(None),
        }
    }
}

fn web_api_client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_default()
    })
}

const STEAM_RESULT_OK: &str = "1";
const STEAM_RESULT_INVALID_PARAMETER: &str = "8";
const STEAM_RESULT_ACCESS_DENIED: &str = "15";
const STEAM_RESULT_NOT_LOGGED_ON: &str = "21";
const STEAM_RESULT_RATE_LIMIT_EXCEEDED: &str = "84";

struct StoreReply {
    status: u16,
    result: Option<String>,
    content_type: Option<String>,
    retry_after: Option<String>,
    error_message: Option<String>,
    bytes: Vec<u8>,
}

impl StoreReply {
    fn requires_session(&self) -> bool {
        (300..400).contains(&self.status)
            || self.result.as_deref() == Some(STEAM_RESULT_NOT_LOGGED_ON)
            || (self.result.as_deref() == Some(STEAM_RESULT_INVALID_PARAMETER)
                && self.error_message.as_deref() == Some("Token is required but was not set."))
    }
}

fn request_store_direct(
    session: &SteamStoreSession,
    request: &StoreRequest,
) -> Result<StoreReply, SteamError> {
    let mut cookie = reqwest::header::HeaderValue::from_str(&session.cookie_header).map_err(|_| {
        log::warn!(target: "steam-sync", "Steam Store request not sent: the session cookie is not a valid header");
        SteamError::SessionRequired
    })?;
    cookie.set_sensitive(true);
    let response = web_api_client()
        .get(request.url())
        .header(reqwest::header::ACCEPT, "application/octet-stream")
        .header(reqwest::header::COOKIE, cookie)
        .send()
        .map_err(|error| SteamError::Other(error.without_url().to_string()))?;
    let status = response.status().as_u16();
    let headers = response.headers();
    let header = |name| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let result = header("x-eresult");
    let content_type = header("content-type");
    let retry_after = header("retry-after");
    let error_message = header("x-error_message");
    let bytes = response
        .bytes()
        .map_err(|error| SteamError::Other(error.without_url().to_string()))?;
    Ok(StoreReply {
        status,
        result,
        content_type,
        retry_after,
        error_message,
        bytes: bytes.to_vec(),
    })
}

fn request_store_in_page(
    page: &mut Option<super::steam_browser::ReusablePage>,
    request: &StoreRequest,
    aborted: &dyn Fn() -> bool,
) -> Result<StoreReply, SteamError> {
    let url = json!(request.url().as_str());
    let script = format!(
        r#"(() => {{
        const url = new URL({url});
        if (location.origin !== url.origin) return null;
        const request = new XMLHttpRequest();
        request.open("GET", url, false);
        request.setRequestHeader("Accept", "application/octet-stream");
        request.overrideMimeType("text/plain; charset=x-user-defined");
        request.send();
        if (!request.responseURL || new URL(request.responseURL).pathname !== url.pathname) return null;
        const body = request.responseText;
        let bytes = "";
        for (let i = 0; i < body.length; i++) bytes += String.fromCharCode(body.charCodeAt(i) & 255);
        return {{
            status: request.status,
            result: request.getResponseHeader("x-eresult"),
            contentType: request.getResponseHeader("content-type"),
            retryAfter: request.getResponseHeader("retry-after"),
            errorMessage: request.getResponseHeader("x-error_message"),
            bytes: btoa(bytes),
        }};
    }})()"#
    );
    let result = (|| {
        if page.is_none() {
            *page = Some(super::steam_browser::ReusablePage::open(
                "https://store.steampowered.com/robots.txt",
                aborted,
            )?);
        }
        page.as_mut()
            .ok_or("the Steam Store page is unavailable")?
            .evaluate(&script, aborted)
    })();
    let data = match result {
        Ok(data) => data,
        Err(error) => {
            *page = None;
            return Err(if aborted() {
                SteamError::Aborted
            } else {
                SteamError::Other(error)
            });
        }
    };
    let status = data["status"].as_u64().ok_or_else(|| {
        log::warn!(target: "steam-sync", "Steam Store page reply has no status");
        SteamError::SessionRequired
    })? as u16;
    let field = |name: &str| data[name].as_str().map(str::to_owned);
    let encoded =
        field("bytes").ok_or_else(|| SteamError::Other("Invalid Steam Store response".into()))?;
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|error| SteamError::Other(error.to_string()))?;
    Ok(StoreReply {
        status,
        result: field("result"),
        content_type: field("contentType"),
        retry_after: field("retryAfter"),
        error_message: field("errorMessage"),
        bytes,
    })
}

fn community_client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(
                steam::STORE_MAX_REDIRECTS,
            ))
            .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
            .user_agent(super::steam_browser::STEAM_USER_AGENT)
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_default()
    })
}

impl SteamAccess for Steam {
    fn store_session(&self) -> Result<SteamStoreSession, SteamError> {
        let aborted = || self.aborted.load(Ordering::SeqCst);
        let page = super::steam_browser::read_page(
            steam::STORE_EXPLORE_URL,
            steam::STORE_CONFIG_SCRIPT,
            &[steam::STORE_EXPLORE_URL],
            &aborted,
        )
        .map_err(SteamError::Other)?;
        if aborted() {
            return Err(SteamError::Aborted);
        }
        if !page.loaded {
            return Err(SteamError::Other(
                "The Steam Store page did not load".into(),
            ));
        }
        let steam_id64 = steam::parse_store_session_config(page.value.as_str(), &page.url)
            .inspect_err(|_| {
                log::warn!(
                    target: "steam-sync",
                    "Steam Store session rejected: ended at {} logged in {}",
                    super::steam_browser::short_url(&page.url),
                    page
                        .value
                        .as_str()
                        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                        .and_then(|info| info.get("logged_in").and_then(Value::as_bool))
                        .map_or("unknown".to_string(), |flag| flag.to_string()),
                )
            })?;
        let cookie_header = page
            .cookies
            .iter()
            .find(|(url, name, value)| {
                url == steam::STORE_EXPLORE_URL && name == "steamLoginSecure" && !value.is_empty()
            })
            .map(|(_, _, value)| format!("steamLoginSecure={value}"))
            .ok_or_else(|| {
                log::warn!(target: "steam-sync", "Steam Store session rejected: no steamLoginSecure cookie for the Store");
                SteamError::SessionRequired
            })?;
        log::info!(target: "steam-sync", "Steam Store session ready");
        Ok(SteamStoreSession {
            steam_id64,
            cookie_header,
            use_store_page: AtomicBool::new(false),
        })
    }

    fn community_session(&self) -> Result<CommunitySession, SteamError> {
        let aborted = || self.aborted.load(Ordering::SeqCst);
        let community = "https://steamcommunity.com/";
        let store = "https://store.steampowered.com/";
        let page = super::steam_browser::read_page(
            steam::COMMUNITY_REFRESH_URL,
            steam::COMMUNITY_STEAM_ID_SCRIPT,
            &[community, store],
            &aborted,
        );
        if aborted() {
            return Err(SteamError::Aborted);
        }
        let page = page.unwrap_or_else(|error| {
            log::warn!(target: "steam-sync", "Steam Community refresh failed, using stored cookies {error}");
            Default::default()
        });
        let refreshed = page.loaded.then(|| {
            let steam_id64 = steam::parse_community_page_steam_id(&page.url, &page.value);
            if steam_id64.is_none() {
                log::info!(
                    target: "steam-sync",
                    "Steam Community session is logged out {}",
                    page.url
                );
            }
            steam_id64
        });
        if !page.loaded {
            log::warn!(target: "steam-sync", "Steam Community refresh failed, using stored cookies");
        }
        let of = |url: &str| -> Vec<(&str, &str)> {
            page.cookies
                .iter()
                .filter(|(u, _, _)| u == url)
                .map(|(_, n, v)| (n.as_str(), v.as_str()))
                .collect()
        };
        let community_cookies = of(community);
        let store_cookies = of(store);
        let has_login_cookie = community_cookies
            .iter()
            .any(|(n, v)| *n == "steamLoginSecure" && !v.is_empty());
        let timezone = community_cookies
            .iter()
            .chain(store_cookies.iter())
            .find(|(n, _)| *n == "timezoneOffset")
            .map(|(_, v)| *v);
        let cookie_header = community_cookies
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(n, v)| format!("{n}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        Ok(CommunitySession {
            login: steam::resolve_community_login(refreshed, has_login_cookie),
            cookie_header,
            time_zone_offset_seconds: steam::parse_timezone_offset_seconds(timezone),
        })
    }

    fn web_api_get(
        &self,
        session: &SteamStoreSession,
        request: &StoreRequest,
    ) -> Result<Value, SteamError> {
        let aborted = || self.aborted.load(Ordering::SeqCst);
        let request_in_page = || {
            let mut page = self
                .store_page
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            request_store_in_page(&mut page, request, &aborted)
        };
        let (reply, via) = if session.use_store_page.load(Ordering::Relaxed) {
            (request_in_page()?, "in-page")
        } else {
            let direct = request_store_direct(session, request)?;
            if direct.requires_session() || matches!(direct.status, 401 | 403) {
                session.use_store_page.store(true, Ordering::Relaxed);
                (request_in_page()?, "in-page")
            } else {
                (direct, "direct")
            }
        };
        let result = reply.result.as_deref();
        if reply.requires_session() {
            log::warn!(
                target: "steam-sync",
                "Steam Store request needs a session: {via} request, status {}, result {}",
                reply.status,
                reply.result.as_deref().unwrap_or("none"),
            );
            return Err(SteamError::SessionRequired);
        }
        let status = match result {
            Some(STEAM_RESULT_ACCESS_DENIED) => 403,
            Some(STEAM_RESULT_RATE_LIMIT_EXCEEDED) => 429,
            _ => reply.status,
        };
        if !(200..300).contains(&status) {
            return Err(SteamError::Http {
                status,
                body: Value::Null,
                retry_after_seconds: steam::parse_retry_after(reply.retry_after.as_deref()),
            });
        }
        if result != Some(STEAM_RESULT_OK)
            || reply
                .content_type
                .as_deref()
                .and_then(|value| value.split(';').next())
                != Some("application/octet-stream")
        {
            return Err(SteamError::Other(format!(
                "Steam Store request failed (result {})",
                result.unwrap_or("missing")
            )));
        }
        request.decode(&reply.bytes)
    }

    fn community_get(
        &self,
        url: &str,
        session: &CommunitySession,
    ) -> Result<CommunityPage, SteamError> {
        let mut request = community_client()
            .get(url)
            .header("Accept", "text/html,application/xhtml+xml");
        if !session.cookie_header.is_empty() {
            request = request.header("Cookie", &session.cookie_header);
        }
        let response = request
            .send()
            .map_err(|e| SteamError::Other(e.to_string()))?;
        let status = response.status().as_u16();
        let final_url = response.url().to_string();
        let retry_after = steam::parse_retry_after(
            response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()),
        );
        let body = response
            .text()
            .map_err(|e| SteamError::Other(e.to_string()))?;
        Ok(CommunityPage {
            status,
            body,
            url: final_url,
            retry_after_seconds: retry_after,
        })
    }
}

/// The achievement counts Steam reported, merged into the local game (the
/// larger of local and Steam).
fn persist_achievement_counts(db: &Db, steam_app_id: &str, schema: u64, unlocked: u64) {
    let key = keys::game("steam", steam_app_id);
    let _ = hydra_core::library_actions::update_game_record(db, &key, |game| {
        for (field, count) in [
            ("achievementCount", schema),
            ("unlockedAchievementCount", unlocked),
        ] {
            let local = game
                .get(field)
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .max(0.0);
            game.insert(field.into(), json!((local as u64).max(count)));
        }
    });
}

fn persist_run_id(db: &Db, id: Option<&str>) {
    match id {
        Some(id) => {
            let _ = db.put(keys::STEAM_SYNC_RUN, &json!({ "syncRunId": id }));
        }
        None => {
            let _ = db.delete(keys::STEAM_SYNC_RUN);
        }
    }
}

/// Start a sync: returns the state after starting (or the running one).
pub fn start(origin: Origin) -> SteamSync {
    let current = state();
    if current.is_syncing() {
        log::info!(target: "steam-sync", "Start ignored, sync already running");
        return current;
    }
    let (db, api) = (crate::app::db(), crate::app::api());
    let abort = Arc::new(AtomicBool::new(false));
    ABORT.with(|a| *a.borrow_mut() = Some(abort.clone()));
    set_state(SteamSync::Running {
        sync_run_id: String::new(),
        phase: hydra_core::integrations::SteamPhase::Starting,
        games_found: 0,
        games_processed: 0,
    });
    let generation = api.auth_generation();
    let can_reconcile = api.is_logged_in() && super::library_sync::has_active_subscription();
    let dry = dry_run();
    if dry {
        eprintln!("[steam-sync] dry run: Hydra writes are printed, not sent");
    }
    std::thread::spawn(move || {
        let hydra = Hydra {
            api: api.clone(),
            dry_run: dry,
        };
        let access = Steam::new(abort.clone());
        let set_state = |next: SteamSync, only_if_running: bool| {
            crate::ui_thread::invoke(move |_| apply_state(next, only_if_running));
        };
        let finished = |payload: Finished| {
            crate::ui_thread::invoke(move |cx| on_finished(payload, origin, cx));
        };
        let aborted = || abort.load(Ordering::SeqCst);
        let persist = |id: Option<&str>| persist_run_id(&db, id);
        let counts = |app: &str, schema: u64, unlocked: u64| {
            persist_achievement_counts(&db, app, schema, unlocked)
        };
        let merge = |progress: &(dyn Fn(usize, usize) + Sync)| {
            super::library_sync::merge_blocking(
                &db,
                &api,
                generation,
                can_reconcile,
                Some(progress),
            );
            crate::ui_thread::invoke(crate::shell::reload_library);
        };
        // the imported games' executables get linked (in the achievement batch)
        let link = |progress: &(dyn Fn(usize, usize) + Sync)| {
            let paths = hydra_core::steam_link::SteamPaths::detect();
            let outcome =
                hydra_core::steam_link::link_installed(&db, &api, &paths, progress, &aborted);
            for app_id in &outcome.linked {
                super::steam_install_watch::after_executable_linked(app_id, true);
            }
            if outcome.changed() {
                crate::ui_thread::invoke(crate::shell::reload_library);
            }
            outcome.linked.len()
        };
        let log = |message: &str| log::info!(target: "steam-sync", "{message}");
        let hooks = RunHooks {
            set_state: &set_state,
            finished: &finished,
            aborted: &aborted,
            persist_run_id: &persist,
            achievement_counts: &counts,
            merge: &merge,
            link_executables: &link,
            log: &log,
        };
        run::run(&hydra, &access, &hooks);
        crate::ui_thread::invoke(|_| {
            ABORT.with(|a| *a.borrow_mut() = None);
        });
    });
    state()
}

/// The sync finished: the library and the Steam card follow.
fn on_finished(payload: Finished, origin: Origin, cx: &mut gpui::App) {
    if let Finished::Ok { .. } = payload {
        super::steam_install_watch::watch_libraries();
        crate::shell::reload_library(cx);
    }
    crate::pages::settings::integrations::on_steam_sync_finished(
        &payload,
        origin == Origin::Manual,
        cx,
    );
}

/// Only a running sync can be cancelled; it settles back to idle.
pub fn cancel() {
    if let SteamSync::Running { sync_run_id, .. } = state() {
        log::info!(
            target: "steam-sync",
            "Cancel requested {}",
            if sync_run_id.is_empty() {
                "(no run id yet)"
            } else {
                &sync_run_id
            }
        );
        set_state(SteamSync::Cancelling { sync_run_id });
        ABORT.with(|a| {
            if let Some(abort) = a.borrow().as_ref() {
                abort.store(true, Ordering::SeqCst);
            }
        });
    }
}

/// The startup sync: once per session, when signed in and linked.
pub fn start_on_startup() {
    if STARTUP_ATTEMPTED.with(|a| a.replace(true)) {
        return;
    }
    if hydra_core::test_mode::skip("Steam startup sync (POST /profile/integrations/steam/sync)") {
        return;
    }
    let Some(api) = Some(crate::app::api()).filter(|api| api.is_logged_in()) else {
        STARTUP_ATTEMPTED.with(|a| *a.borrow_mut() = false);
        return;
    };
    std::thread::spawn(move || {
        // A few seconds after launch: its hidden Steam page (a WebView2 and its processes)
        // otherwise starts while the main window draws its first frame, which it delayed by
        // half a second on a slow PC.
        std::thread::sleep(STARTUP_SYNC_DELAY);
        match api.get(run::INTEGRATION_ENDPOINT, &[], Options::default()) {
            Ok(status) if status.get("connected").and_then(|c| c.as_bool()) == Some(true) => {
                crate::ui_thread::invoke(|_| {
                    start(Origin::Startup);
                });
            }
            Ok(_) => {}
            Err(error) => log::error!(target: "steam-sync", "Steam startup sync failed {error}"),
        }
    });
}

/// How long after launch the startup Steam sync begins ([`start_on_startup`]).
const STARTUP_SYNC_DELAY: std::time::Duration = std::time::Duration::from_secs(5);

/// Sign-out or an account switch: the next session syncs at startup again.
pub fn reset_startup() {
    STARTUP_ATTEMPTED.with(|a| *a.borrow_mut() = false);
    clear_reconnect_required();
}

thread_local! {
    /// The last game page sync's (user, page, eligible copies)
    static PAGE_SYNC_KEY: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The game page's sync effect: once per (user, page, eligible copies), the
/// Steam copies sync their playtime and achievements.
pub fn on_game_page(
    shop: &str,
    object_id: &str,
    group: Option<&hydra_core::library::Presentation>,
) {
    if hydra_core::test_mode::skip("Steam / Epic game page sync (PUT .../games/{id})") {
        return;
    }
    let eligible: Vec<&hydra_core::library::LibraryGame> = group
        .map(|g| g.members.iter().collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|m| m.shop() == "steam" || (m.shop() == "epic" && m.flag("hasActiveEpicImport")))
        .collect();
    let mut keys: Vec<String> = eligible.iter().map(|m| m.identity_key()).collect();
    keys.sort();
    let user = crate::app::user_details()
        .and_then(|u| u.get("id").cloned())
        .unwrap_or(Value::Null);
    let key = json!([user, shop, object_id, keys]).to_string();
    if PAGE_SYNC_KEY.with(|k| std::mem::replace(&mut *k.borrow_mut(), key.clone()) == key) {
        return;
    }
    for member in eligible {
        if member.shop() == "steam" {
            sync_game_on_game_page(member.object_id());
        } else {
            super::epic::sync_game_on_game_page(member.object_id());
        }
    }
}

/// A Steam-imported game's playtime and achievements, refreshed when its
/// page opens (after a full sync).
pub fn sync_game_on_game_page(steam_app_id: &str) {
    if !steam_app_id
        .bytes()
        .next()
        .is_some_and(|b| (b'1'..=b'9').contains(&b))
        || steam_app_id.len() > 10
        || !steam_app_id.bytes().all(|b| b.is_ascii_digit())
    {
        return;
    }
    let (db, api) = (crate::app::db(), crate::app::api());
    super::steam_install_watch::refresh_executable(steam_app_id);
    let key = keys::game("steam", steam_app_id);
    let eligible = api.is_logged_in()
        && db.get_in::<Value>(keys::GAMES, &key).is_some_and(|g| {
            g.get("isDeleted") != Some(&Value::Bool(true))
                && g.get("hasActiveSteamImport") == Some(&Value::Bool(true))
        });
    if !eligible || !PAGE_SYNCS.with(|p| p.borrow_mut().insert(steam_app_id.to_string())) {
        return;
    }
    // a running full sync goes first
    if state().is_syncing() {
        let app = steam_app_id.to_string();
        PAGE_SYNCS.with(|p| p.borrow_mut().remove(&app));
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            crate::ui_thread::invoke(move |_| sync_game_on_game_page(&app));
        });
        return;
    }
    let app = steam_app_id.to_string();
    std::thread::spawn(move || {
        let abort = Arc::new(AtomicBool::new(false));
        let result = collect_game_payload(&db, &api, &app, &abort)
            .and_then(|payload| publish_and_merge(&db, &api, &app, &payload));
        let changed = match result {
            Ok(changed) => {
                log::info!(target: "steam-sync", "Steam game page sync finished {app}");
                changed
            }
            Err(error) if is_account_state(&error) => {
                log::warn!(target: "steam-sync", "Steam game page sync failed {app} {error}");
                false
            }
            Err(error) => {
                log::error!(target: "steam-sync", "Steam game page sync failed {app} {error}");
                false
            }
        };
        crate::ui_thread::invoke(move |cx| {
            PAGE_SYNCS.with(|p| p.borrow_mut().remove(&app));
            if changed {
                crate::shell::reload_library(cx);
            }
        });
    });
}

/// The sync payload of one game (blocking).
fn collect_game_payload(
    db: &Db,
    api: &Arc<HydraApi>,
    app: &str,
    abort: &Arc<AtomicBool>,
) -> Result<Value, SteamError> {
    let hydra = Hydra {
        api: api.clone(),
        dry_run: dry_run(),
    };
    let access = Steam::new(abort.clone());
    let set_state = |_: SteamSync, _: bool| {};
    let finished = |_: Finished| {};
    let aborted = || abort.load(Ordering::SeqCst);
    let persist = |_: Option<&str>| {};
    let counts =
        |id: &str, schema: u64, unlocked: u64| persist_achievement_counts(db, id, schema, unlocked);
    let merge = |_: &(dyn Fn(usize, usize) + Sync)| {};
    let link = |_: &(dyn Fn(usize, usize) + Sync)| 0;
    let log = |message: &str| log::info!(target: "steam-sync", "{message}");
    let hooks = RunHooks {
        set_state: &set_state,
        finished: &finished,
        aborted: &aborted,
        persist_run_id: &persist,
        achievement_counts: &counts,
        merge: &merge,
        link_executables: &link,
        log: &log,
    };
    run::collect_game_sync_payload(&hydra, &access, &hooks, app)
}

/// The payload up, the account's copy merged into the local game. True
/// when the local game changed (the library reloads).
fn publish_and_merge(
    db: &Db,
    api: &Arc<HydraApi>,
    app: &str,
    payload: &Value,
) -> Result<bool, SteamError> {
    let hydra = Hydra {
        api: api.clone(),
        dry_run: dry_run(),
    };
    // the collection order revision before the account's copy is read
    let collection_order_revision = hydra_core::library_actions::collection_order_revision(None);
    let Some(remote) = run::publish_game(&hydra, app, payload)? else {
        return Ok(false);
    };
    let remote = remote.as_object().cloned().unwrap_or_default();
    let updated =
        hydra_core::library_actions::update_game_record(db, &keys::game("steam", app), |game| {
            *game = hydra_core::library_sync::merge_imported_profile_game(
                game,
                &remote,
                Some(collection_order_revision),
            );
        });
    Ok(matches!(updated, Ok(Some(_))))
}

// ---- the sync after a Steam game exits -------------------------------------

const EXIT_SYNC_DELAYS: [Duration; 2] = [Duration::from_secs(10), Duration::from_secs(30)];

/// The pending exit syncs by game key (their abort flags).
static EXIT_SYNCS: std::sync::Mutex<Vec<(String, Arc<AtomicBool>)>> =
    std::sync::Mutex::new(Vec::new());

/// Whether a full sync runs (from any thread).
static FULL_SYNC_RUNNING: AtomicBool = AtomicBool::new(false);

/// Cancel the game's pending exit sync.
pub fn cancel_exit_sync(key: &str) {
    let mut pending = EXIT_SYNCS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(index) = pending.iter().position(|(k, _)| k == key) {
        let (_, abort) = pending.remove(index);
        abort.store(true, Ordering::SeqCst);
        log::info!(target: "steam-sync", "Cancelled Steam game exit sync {key}");
    }
}

/// The achievements as sorted `name:unlockTime` pairs.
fn achievement_fingerprint(payload: &Value) -> Option<Vec<String>> {
    let list = payload.get("achievements")?.as_array()?;
    let mut prints: Vec<String> = list
        .iter()
        .map(|a| {
            format!(
                "{}:{}",
                a.get("name").and_then(Value::as_str).unwrap_or_default(),
                a.get("unlockTime")
                    .map(Value::to_string)
                    .unwrap_or_default()
            )
        })
        .collect();
    prints.sort();
    Some(prints)
}

/// Playtime, last played, or (when sent) the achievements changed.
fn exit_payload_changed(previous: &Value, current: &Value) -> bool {
    if previous.get("playTimeInSeconds") != current.get("playTimeInSeconds")
        || previous.get("lastPlayedAt") != current.get("lastPlayedAt")
    {
        return true;
    }
    if current.get("achievements").is_none_or(Value::is_null) {
        return false;
    }
    achievement_fingerprint(previous) != achievement_fingerprint(current)
}

/// 10s and 30s after the game closed, the game's Steam playtime and
/// achievements go up (the second only when they changed since the first,
/// or the first failed).
pub fn schedule_exit_sync(key: &str, steam_app_id: &str, db: Arc<Db>, api: Arc<HydraApi>) {
    if hydra_core::test_mode::skip("Steam game exit sync") {
        return;
    }
    cancel_exit_sync(key);
    let abort = Arc::new(AtomicBool::new(false));
    EXIT_SYNCS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((key.to_string(), abort.clone()));
    let (key, app) = (key.to_string(), steam_app_id.to_string());
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let mut first_succeeded = false;
        let mut last_published: Option<Value> = None;
        for (attempt, delay) in EXIT_SYNC_DELAYS.into_iter().enumerate() {
            if let Some(wait) = delay.checked_sub(started.elapsed()) {
                std::thread::sleep(wait);
            }
            // a running full sync goes first
            while FULL_SYNC_RUNNING.load(Ordering::SeqCst) && !abort.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(500));
            }
            if abort.load(Ordering::SeqCst) {
                return;
            }
            let result = collect_game_payload(&db, &api, &app, &abort).and_then(|payload| {
                if abort.load(Ordering::SeqCst) {
                    return Ok(false);
                }
                let publish = attempt == 0
                    || !first_succeeded
                    || last_published
                        .as_ref()
                        .is_none_or(|previous| exit_payload_changed(previous, &payload));
                if !publish {
                    return Ok(false);
                }
                let changed = publish_and_merge(&db, &api, &app, &payload)?;
                last_published = Some(payload);
                if changed {
                    crate::ui_thread::invoke(crate::shell::reload_library);
                }
                Ok(true)
            });
            match result {
                Ok(published) => {
                    if attempt == 0 {
                        first_succeeded = true;
                    }
                    log::info!(
                        target: "steam-sync",
                        "Steam game exit sync finished {key} {} (published: {published})",
                        attempt + 1
                    );
                }
                Err(_) if abort.load(Ordering::SeqCst) => return,
                Err(error) if attempt == 0 => {
                    first_succeeded = false;
                    log::info!(target: "steam-sync", "First Steam game exit sync failed {key} {error}");
                }
                Err(error) if is_account_state(&error) => log::warn!(
                    target: "steam-sync",
                    "Steam game exit sync failed after both attempts {key} {error}"
                ),
                Err(error) => log::error!(
                    target: "steam-sync",
                    "Steam game exit sync failed after both attempts {key} {error}"
                ),
            }
        }
        let mut pending = EXIT_SYNCS.lock().unwrap_or_else(|e| e.into_inner());
        pending.retain(|(k, a)| !(k == &key && Arc::ptr_eq(a, &abort)));
    });
}

/// A sync that stopped on the account's state, not on a failure: no Steam
/// session, another Steam account, a private profile, Steam's rate limit, or
/// another sync on the way.
fn is_account_state(error: &SteamError) -> bool {
    matches!(
        error,
        SteamError::Aborted
            | SteamError::InProgress
            | SteamError::PrivateProfile
            | SteamError::RateLimited
            | SteamError::RunNotPending
            | SteamError::SessionRequired
            | SteamError::AccountMismatch
    )
}

/// Dev hook: read the Community session through the hidden page and print
/// the login state and cookie names (never their values).
pub fn dev_community_probe() {
    std::thread::spawn(|| {
        let access = Steam::new(Arc::new(AtomicBool::new(false)));
        let page = super::steam_browser::read_page(
            steam::COMMUNITY_REFRESH_URL,
            steam::COMMUNITY_STEAM_ID_SCRIPT,
            &[
                "https://steamcommunity.com/",
                "https://store.steampowered.com/",
            ],
            &|| false,
        );
        match page {
            Ok(page) => eprintln!(
                "[steam-sync] probe: loaded={} url={} value={} cookies={:?}",
                page.loaded,
                page.url,
                page.value,
                page.cookies
                    .iter()
                    .map(|(u, n, _)| format!("{u}{n}"))
                    .collect::<Vec<_>>()
            ),
            Err(error) => eprintln!("[steam-sync] probe failed: {error}"),
        }
        match access.community_session() {
            Ok(session) => eprintln!(
                "[steam-sync] probe: login={:?} timezone={} cookie header names={:?}",
                session.login,
                session.time_zone_offset_seconds,
                session
                    .cookie_header
                    .split("; ")
                    .filter_map(|c| c.split('=').next())
                    .collect::<Vec<_>>()
            ),
            Err(error) => eprintln!("[steam-sync] probe session failed: {error}"),
        }
    });
}

/// Dev hook: show a sync state without running one (screenshots).
pub fn simulate(next: SteamSync) {
    set_state(next);
}

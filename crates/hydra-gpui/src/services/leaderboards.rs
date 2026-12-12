//! The leaderboards API: GETs through a 60s response cache that also joins
//! requests already on their way, the request attribution (`?source=`), and
//! the week-end clear.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::App;
use hydra_core::api::{ApiError, Options};
use hydra_core::leaderboards::{self as lb, Request};
use serde_json::Value;

use crate::{app, ui_thread};

#[derive(Clone, Debug)]
pub enum FetchError {
    /// a 400 (older backends reject some params)
    BadRequest,
    /// a request that needs the session without one
    SignedOut,
    /// a 404 (an API without the route, such as the leaderboards bundle)
    NotFound,
    Other(String),
}

type Done = Box<dyn FnOnce(Result<Value, FetchError>, &mut App)>;

/// The `source` the next matching request carries.
struct Attribution {
    path: String,
    scope: String,
    period: String,
    source: String,
    expires_at: i64,
}

const SOURCE_ATTRIBUTION_MS: i64 = 10_000;

#[derive(Default)]
struct State {
    cache: lb::ResponseCache,
    in_flight: HashMap<String, Vec<Done>>,
    attribution: Option<Attribution>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The signed-in account's id (the cache key's account part).
pub fn account_id() -> Option<String> {
    viewer().map(|v| v.id)
}

/// The signed-in user, as the leaderboards show them.
pub fn viewer() -> Option<lb::User> {
    app::user_details().and_then(|u| lb::normalize_user(&u))
}

/// The last answer for `request`, fresh or not (shown while it loads again).
pub fn peek_stale(request: &Request) -> Option<Value> {
    let key = request.key(account_id().as_deref());
    with(|s| s.cache.peek_stale(&key))
}

/// A `?source=` tag waits for the next matching request: a prefetch must not
/// take it.
pub fn attribution_pending() -> bool {
    with(|s| {
        s.attribution
            .as_ref()
            .is_some_and(|a| app::now_ms() <= a.expires_at)
    })
}

pub fn evict(request: &Request) {
    let key = request.key(account_id().as_deref());
    with(|s| s.cache.evict(&key));
}

/// The week ended: every cached answer goes.
pub fn clear() {
    with(|s| s.cache.clear());
}

/// The next matching request carries `source`.
pub fn attribute(path: String, scope: String, period: String, source: String) {
    with(|s| {
        s.attribution = Some(Attribution {
            path,
            scope,
            period,
            source,
            expires_at: app::now_ms() + SOURCE_ATTRIBUTION_MS,
        })
    });
}

fn take_source(request: &Request) -> Option<String> {
    with(|s| {
        let pending = s.attribution.as_ref()?;
        if app::now_ms() > pending.expires_at {
            s.attribution = None;
            return None;
        }
        let period = request.param("window").or(request.param("range"));
        if pending.path != request.path
            || request.param("scope") != Some(pending.scope.as_str())
            || period != Some(pending.period.as_str())
        {
            return None;
        }
        s.attribution.take().map(|a| a.source)
    })
}

/// A cached answer, a request already on its way, or a new GET on a worker
/// thread. `done` runs on the UI thread, never
/// synchronously.
pub fn fetch(
    request: &Request,
    done: impl FnOnce(Result<Value, FetchError>, &mut App) + 'static,
    cx: &mut App,
) {
    let key = request.key(account_id().as_deref());
    if let Some(cached) = with(|s| s.cache.peek(&key, app::now_ms())) {
        // never inside the caller's update (a page asks while it renders and
        // `done` updates that page): after the current effects
        cx.defer(move |cx| done(Ok(cached), cx));
        return;
    }
    let first = with(|s| {
        let waiting = s.in_flight.entry(key.clone()).or_default();
        waiting.push(Box::new(done));
        waiting.len() == 1
    });
    if !first {
        return;
    }
    let generation = with(|s| s.cache.generation());
    let mut params = request.params.clone();
    if let Some(source) = take_source(request) {
        log::info!(target: "renderer", "leaderboards: {} tagged with source={source}", request.path);
        params.push(("source".into(), source));
    }
    let api = app::api();
    let path = request.path.clone();
    let options = Options {
        needs_auth: request.needs_auth,
        timeout: None,
    };
    ui_thread::spawn(
        "leaderboards-get",
        move || {
            let query: Vec<(&str, String)> = params
                .iter()
                .map(|(k, v)| (k.as_str(), v.clone()))
                .collect();
            api.get(&path, &query, options)
                .map_err(|error| match error {
                    ApiError::Status { status: 400, .. } => FetchError::BadRequest,
                    ApiError::Status { status: 404, .. } => FetchError::NotFound,
                    ApiError::NotLoggedIn => FetchError::SignedOut,
                    other => FetchError::Other(other.to_string()),
                })
        },
        move |result, cx| finish(&key, result, generation, cx),
    );
}

fn finish(key: &str, result: Result<Value, FetchError>, generation: u64, cx: &mut App) {
    if let Ok(value) = &result {
        with(|s| s.cache.store(key, value.clone(), app::now_ms(), generation));
    }
    match &result {
        Err(FetchError::Other(message)) => {
            log::error!(target: "renderer", "leaderboards: request failed ({key}): {message}")
        }
        Err(FetchError::BadRequest) => {
            log::warn!(target: "renderer", "leaderboards: request rejected (400) ({key})")
        }
        Err(FetchError::SignedOut) => {
            log::warn!(target: "renderer", "leaderboards: signed out ({key})")
        }
        Err(FetchError::NotFound) => {
            log::warn!(target: "renderer", "leaderboards: no such route ({key})")
        }
        Ok(_) => {}
    }
    let waiting = with(|s| s.in_flight.remove(key)).unwrap_or_default();
    for done in waiting {
        done(result.clone(), cx);
    }
}

//! The Epic Games integration in the app: the connection state, sign-in
//! and disconnect, and the library sync (the startup sync too), over
//! `hydra-epic`.
//!
//! State lives on the UI thread like the other services; Legendary, the
//! session store and the Hydra API run on worker threads that report back
//! with `ui_thread::invoke`. Workers check `is_current` (the Hydra
//! account and the confirmed link) before every write.
//!
//! `HYDRA_EPIC_DRY_RUN=1` skips the integration's writes to the Hydra API
//! (link, unlink and sync runs) so test runs never touch a real account's
//! Epic link; reads and local work still happen. Without Legendary it also
//! lets Connect open the Epic sign-in window and stops before `auth --code`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_db::{Db, keys};
use hydra_epic::imports::{self, LinkFilter};
use hydra_epic::library::{self, SnapshotGame};
use hydra_epic::protocol::{self, Connection, SyncRun};
use hydra_epic::runner::{self, AuthRunner};
use hydra_epic::session::{AuthContext, Context, SessionProvider};
use hydra_epic::snapshot::{Chunk, build_chunks};
use hydra_epic::sources::{self, PlaytimeSource};
use hydra_epic::store::{Bundle, SessionState, Store, Stored};
use hydra_epic::sync::{self as orchestrator, Finished, Journal, SyncState};
use hydra_epic::{Cancel, EpicError, legendary, managed};
use serde_json::{Value, json};

use super::epic_auth_window::{self as window, Outcome};

const EPIC_ENDPOINT: &str = protocol::EPIC_ENDPOINT;
const HYDRA_TIMEOUT: Duration = Duration::from_secs(20);

fn hydra_options() -> Options {
    Options {
        needs_auth: true,
        timeout: Some(HYDRA_TIMEOUT),
    }
}

fn dry_run() -> bool {
    hydra_epic::runtime::dry_run()
}

fn legendary_reason(reason: Option<&str>) -> bool {
    matches!(reason, Some("legendary-missing" | "legendary-unavailable"))
}

/// The HYDRA_EPIC_DRY_RUN guard for writes to the Epic endpoints.
fn write_guard(what: &str) -> Result<(), ApiError> {
    if dry_run() {
        eprintln!("[epic] dry run: skipped {what}");
        return Err(ApiError::Status {
            status: 503,
            body: None,
        });
    }
    Ok(())
}

/// Percent-encodes a URL component (all but `A-Z a-z 0-9 - _ . ! ~ * ' ( )`).
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

// ---- shared services (thread-safe) ------------------------------------

pub(crate) struct Shared {
    pub(crate) provider: SessionProvider,
    pub(crate) playtime: PlaytimeSource,
    pub(crate) user_data: PathBuf,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

pub(crate) fn shared() -> Option<Arc<Shared>> {
    SHARED.get().cloned()
}

/// The auth context: the API environment, the JWT's userId and the
/// generation (bumped on every account change).
static AUTH: Mutex<Option<AuthContext>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(1);
static QUERY_REVISION: AtomicU64 = AtomicU64::new(0);

pub fn auth_context() -> Option<AuthContext> {
    AUTH.lock().ok().and_then(|a| a.clone())
}

fn is_auth_current(context: &AuthContext) -> bool {
    auth_context().as_ref() == Some(context)
}

fn jwt_user_id(token: &str) -> Option<String> {
    use base64::Engine;
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    claims
        .get("userId")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn compute_auth(db: &Db, generation: u64) -> Option<AuthContext> {
    let auth: Value = db.get(keys::AUTH)?;
    let user_id = jwt_user_id(auth.get("accessToken")?.as_str()?)?;
    Some(AuthContext {
        environment: hydra_core::config::api_url()
            .trim_end_matches('/')
            .to_string(),
        user_id,
        generation,
    })
}

/// The confirmed link the workers check (from the last public state).
#[derive(Clone, Debug, PartialEq)]
struct Link {
    hydra_user_id: Option<String>,
    confirmed: bool,
    busy: bool,
    connection: Option<Connection>,
}

static LINK: Mutex<Option<Link>> = Mutex::new(None);

/// The context is still current: the same account, its link confirmed,
/// unchanged and idle.
pub(crate) fn sync_current(context: &Context) -> bool {
    is_auth_current(&context.auth)
        && LINK
            .lock()
            .ok()
            .and_then(|l| l.clone())
            .is_some_and(|link| {
                link.confirmed
                    && !link.busy
                    && link
                        .connection
                        .as_ref()
                        .is_some_and(|c| c.same_link(&context.connection))
            })
}

/// Like [`sync_current`], but the previously linked cache is enough (an
/// explicit offline launch); the link needn't be confirmed by the server.
pub(crate) fn local_current(context: &Context) -> bool {
    is_auth_current(&context.auth)
        && LINK
            .lock()
            .ok()
            .and_then(|l| l.clone())
            .is_some_and(|link| {
                link.hydra_user_id.as_deref() == Some(context.auth.user_id.as_str())
                    && !link.busy
                    && link
                        .connection
                        .as_ref()
                        .is_some_and(|c| c.same_link(&context.connection))
            })
}

/// The current context from the cached link, no network.
pub(crate) fn capture_local() -> Option<Context> {
    let auth = auth_context()?;
    let connection = LINK.lock().ok()?.as_ref()?.connection.clone()?;
    let context = Context { auth, connection };
    local_current(&context).then_some(context)
}

/// The current context from a worker thread: a fresh connection read on
/// the UI thread, waited for here. Never call it on the UI thread.
pub(crate) fn capture_blocking(cancel: &Cancel) -> Result<Context, EpicError> {
    let (sender, receiver) = std::sync::mpsc::channel();
    crate::ui_thread::invoke(move |_| {
        capture(move |result| {
            let _ = sender.send(result);
        })
    });
    loop {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(result) => return result.map_err(|code| EpicError::new(&code)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if !cancel.is_cancelled() => {}
            Err(_) => return Err(EpicError::cancelled()),
        }
    }
}

/// For the managed installs: the account's copy of the game as this link's
/// import, with its DLCs.
pub(crate) fn own_import(
    api: &HydraApi,
    context: &Context,
    object_id: &str,
) -> Result<Option<hydra_epic::service::OwnedImport>, EpicError> {
    let owned = own_game_value(api, context, object_id)?;
    let Some((result, artifact_ids)) = owned else {
        return Ok(None);
    };
    let (namespace, catalog_item_id) = object_id.split_once(':').unwrap_or_default();
    let dlcs = library::parse_snapshot_dlcs(
        result.get("epicImport").and_then(|i| i.get("dlcs")),
        &library::DlcOwner {
            namespace,
            catalog_item_id,
            artifact_ids: &artifact_ids,
        },
    );
    Ok(Some(hydra_epic::service::OwnedImport {
        connection_id: context.connection.connection_id.clone(),
        artifact_ids,
        dlcs,
    }))
}

// ---- the public state ---------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct PublicState {
    pub hydra_logged_in: bool,
    pub hydra_user_id: Option<String>,
    /// Why the integration is unavailable (None: available)
    pub reason: Option<String>,
    /// None: no Hydra account; Some(None): no Epic link
    pub connection: Option<Option<Connection>>,
    pub confirmed: bool,
    pub session_state: SessionState,
    /// The running operation: (id, status)
    pub operation: Option<(String, &'static str)>,
    pub error: Option<String>,
    pub sign_in_dry_run: bool,
}

impl PublicState {
    pub fn connected(&self) -> Option<&Connection> {
        self.connection.as_ref().and_then(Option::as_ref)
    }

    pub fn operation_status(&self) -> Option<&'static str> {
        self.operation.as_ref().map(|(_, s)| *s)
    }
}

struct Cached {
    context: AuthContext,
    connection: Option<Connection>,
    session_state: SessionState,
    refresh_expires_at: Option<i64>,
    error: Option<String>,
}

impl Cached {
    fn from_stored(context: &AuthContext, stored: Option<&Stored>) -> Cached {
        Cached {
            context: context.clone(),
            connection: stored.map(|s| s.connection.clone()),
            session_state: stored.map_or(SessionState::Missing, |s| s.session_state),
            refresh_expires_at: stored
                .and_then(|s| s.bundle.as_ref())
                .and_then(Bundle::refresh_expires_at),
            error: None,
        }
    }
}

struct Operation {
    id: String,
    context: AuthContext,
    cancel: Cancel,
    status: &'static str,
    cancelled: bool,
    runner: Option<Arc<AuthRunner>>,
    task: bool,
    finished: bool,
}

struct SyncOp {
    context: Context,
    cancel: Cancel,
}

#[derive(Default)]
struct Epic {
    state: Option<PublicState>,
    state_context: Option<AuthContext>,
    cached: Option<Cached>,
    operation: Option<Operation>,
    first_link_pending: bool,
    sync: SyncState,
    sync_op: Option<SyncOp>,
    sync_preparing: bool,
    startup_attempted: HashSet<String>,
}

type Then = Box<dyn FnOnce(PublicState)>;
type Done = Box<dyn FnOnce(OperationResult)>;

thread_local! {
    static EPIC: RefCell<Epic> = RefCell::new(Epic::default());
    /// Connection read continuations by query token (they stay on this
    /// thread).
    static THEN: RefCell<std::collections::HashMap<u64, Then>> = RefCell::new(Default::default());
    /// The pending result of a sign-in or disconnect, by operation id.
    static DONE: RefCell<std::collections::HashMap<String, Done>> = RefCell::new(Default::default());
}

static TOKENS: AtomicU64 = AtomicU64::new(0);

fn with<R>(f: impl FnOnce(&mut Epic) -> R) -> R {
    EPIC.with(|e| f(&mut e.borrow_mut()))
}

fn register_done(id: &str, done: impl FnOnce(OperationResult) + 'static) {
    DONE.with(|d| d.borrow_mut().insert(id.to_string(), Box::new(done)));
}

/// Answers the caller of an operation's sign-in or disconnect (once).
fn resolve_done(id: &str, result: OperationResult) {
    if let Some(done) = DONE.with(|d| d.borrow_mut().remove(id)) {
        done(result);
    }
}

/// A credentials cleanup failed (read inside `with`, so not in Epic).
static CLEANUP_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Marks the cleanup failed (a managed stop couldn't clear credentials).
pub(crate) fn set_cleanup_failed() {
    CLEANUP_FAILED.store(true, Ordering::SeqCst);
}

fn availability() -> Option<String> {
    if CLEANUP_FAILED.load(Ordering::SeqCst) {
        return Some("cleanup-failed".into());
    }
    legendary::availability().map(str::to_string)
}

fn now_ms() -> i64 {
    hydra_epic::time::now_ms()
}

/// init() ran (the shared session store exists).
pub fn ready() -> bool {
    SHARED.get().is_some()
}

/// The current public state.
pub fn state() -> Option<PublicState> {
    with(|e| e.state.clone())
}

pub fn sync_state() -> SyncState {
    with(|e| e.sync.clone())
}

fn matches(a: Option<&AuthContext>, b: &AuthContext) -> bool {
    a == Some(b)
}

/// The public state for `context` (None: signed out of Hydra).
fn snapshot(e: &Epic, context: Option<&AuthContext>) -> PublicState {
    let reason = availability();
    let sign_in_dry_run = dry_run() && legendary_reason(reason.as_deref());
    let Some(context) = context else {
        return PublicState {
            hydra_logged_in: false,
            hydra_user_id: None,
            reason,
            connection: None,
            confirmed: false,
            session_state: SessionState::Missing,
            operation: None,
            error: None,
            sign_in_dry_run,
        };
    };
    let cached = e
        .cached
        .as_ref()
        .filter(|c| matches(Some(&c.context), context));
    let previous = e
        .state
        .as_ref()
        .filter(|_| matches(e.state_context.as_ref(), context));
    let active = e
        .operation
        .as_ref()
        .filter(|op| !op.cancelled && is_auth_current(&op.context));
    let error = cached
        .and_then(|c| c.error.clone())
        .or_else(|| previous.and_then(|p| p.error.clone()));
    let session_state = match cached {
        Some(c)
            if c.session_state == SessionState::Ready
                && c.refresh_expires_at.is_some_and(|at| at <= now_ms()) =>
        {
            SessionState::Expired
        }
        Some(c) => c.session_state,
        None => SessionState::Missing,
    };
    PublicState {
        hydra_logged_in: true,
        hydra_user_id: Some(context.user_id.clone()),
        reason,
        connection: Some(
            previous
                .and_then(|p| p.connection.clone())
                .or_else(|| cached.map(|c| c.connection.clone()))
                .unwrap_or(None),
        ),
        confirmed: previous.is_some_and(|p| p.confirmed),
        session_state,
        operation: active.map(|op| (op.id.clone(), op.status)),
        error,
        sign_in_dry_run,
    }
}

/// The new state goes public.
fn publish(next: PublicState, context: Option<AuthContext>) {
    let old = with(|e| {
        let old = e.state.clone();
        e.state = Some(next.clone());
        e.state_context = context.clone();
        old
    });
    if let Ok(mut link) = LINK.lock() {
        *link = Some(Link {
            hydra_user_id: next.hydra_user_id.clone(),
            confirmed: next.confirmed,
            busy: next.operation.is_some(),
            connection: next.connected().cloned(),
        });
    }
    // the first link and the startup/authenticated sync trigger
    let connected = next.connected().cloned();
    let old_connected = old.as_ref().and_then(|o| o.connected().cloned());
    if next.confirmed
        && connected.is_some()
        && old_connected.is_none()
        && next.operation_status() == Some("connecting")
    {
        with(|e| e.first_link_pending = true);
    }
    if next.confirmed
        && let Some(connection) = &connected
        && next.operation.is_none()
    {
        let changed = with(|e| e.first_link_pending)
            || old.as_ref().is_none_or(|o| {
                !o.confirmed
                    || o.hydra_user_id != next.hydra_user_id
                    || o.connected()
                        .is_none_or(|c| c.connection_id != connection.connection_id)
                    || o.operation.is_some()
            });
        if changed {
            let first_link = with(|e| std::mem::replace(&mut e.first_link_pending, false));
            let authenticated = old.as_ref().and_then(PublicState::operation_status)
                == Some("connecting")
                && next.session_state == SessionState::Ready;
            crate::ui_thread::invoke(move |_| {
                if authenticated {
                    sync_authenticated(first_link);
                } else {
                    sync_startup(first_link);
                }
            });
        }
    }
    if old.as_ref() != Some(&next) {
        let link = |state: &PublicState| {
            (
                state.confirmed,
                state.hydra_user_id.clone(),
                state.connected().map(|c| c.connection_id.clone()),
            )
        };
        if connected.is_some() && old.as_ref().map(link) != Some(link(&next)) {
            crate::ui_thread::invoke(crate::shell::epic_connection_changed);
        }
        crate::pages::settings::integrations::on_epic_state(old.as_ref(), &next);
    }
}

/// Publishes the state for `context`, with `error` when given (nothing for
/// a stale context).
fn emit(context: Option<&AuthContext>, error: Option<&str>) {
    if let Some(context) = context
        && !is_auth_current(context)
    {
        return;
    }
    let mut next = with(|e| snapshot(e, context));
    if let Some(error) = error {
        next.error = Some(error.into());
    }
    publish(next, context.cloned());
}

// ---- init and the auth context ------------------------------------------

/// Starts the integration (and the startup sync when signed in).
pub fn init(user_data: &Path) {
    // the API client for the watcher's thread (app::api() is UI-thread only)
    let _ = WATCHER_API.set(crate::app::api());
    let store = Store::new(user_data);
    let _ = SHARED.set(Arc::new(Shared {
        provider: SessionProvider::new(store, user_data.to_path_buf()),
        playtime: PlaytimeSource::default(),
        user_data: user_data.to_path_buf(),
    }));
    if let Some(reason) = legendary::availability() {
        log::warn!(
            "[epic] Legendary unavailable ({reason}); looked in: {:?}",
            legendary::search_dirs()
        );
    }
    // the managed installs
    if let Some(shared) = shared() {
        super::epic_managed::build(shared);
    }
    if let Some(db) = Some(crate::app::db())
        && let Ok(mut auth) = AUTH.lock()
    {
        *auth = compute_auth(&db, GENERATION.load(Ordering::SeqCst));
    }
    let user_data = user_data.to_path_buf();
    std::thread::spawn(move || {
        // Crash recovery touches only our own folders; Legendary never runs here.
        let temporary = runner::cleanup_temporary_sessions(&user_data);
        let managed = managed::cleanup_all_credentials(&user_data);
        let opened = shared().map(|s| s.provider.store.open().map(|_| ()));
        crate::ui_thread::invoke(move |_| {
            if temporary.is_err() || managed.is_err() {
                CLEANUP_FAILED.store(true, Ordering::SeqCst);
            }
            if let Some(Err(error)) = opened {
                log::error!("[epic] session store: {error}");
            }
            if auth_context().is_some() {
                // the startup sync
                sync_startup(false);
            } else {
                emit(None, None);
            }
            super::epic_managed::dev_store_scan();
        });
        // last, on Linux: the ownership tokens
        super::epic_linux::reconcile_ownership_tokens();
    });
}

/// Called whenever the user may have changed (sign-in, sign-out, a
/// refreshed /profile/me).
pub fn on_auth_maybe_changed() {
    // Before init() the account is read there; nothing to compare yet.
    if SHARED.get().is_none() {
        return;
    }
    let Some(db) = Some(crate::app::db()) else {
        return;
    };
    let previous = auth_context();
    let next = compute_auth(&db, previous.as_ref().map_or(0, |p| p.generation));
    let same = match (&previous, &next) {
        (Some(a), Some(b)) => a.environment == b.environment && a.user_id == b.user_id,
        (None, None) => true,
        _ => false,
    };
    if same {
        return;
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let next = next.map(|mut c| {
        c.generation = generation;
        c
    });
    if let Ok(mut auth) = AUTH.lock() {
        *auth = next.clone();
    }
    // A sign-in or sign-out: imports of another account go.
    let changed = imports::clear_stale_imports(&db, None, LinkFilter::Any, &|| true);
    if changed > 0 {
        crate::ui_thread::invoke(crate::shell::reload_library);
    }
    auth_context_changed();
}

/// The account changed: running work stops and the state is read again.
fn auth_context_changed() {
    QUERY_REVISION.fetch_add(1, Ordering::SeqCst);
    invalidate_sync();
    // the managed installs stop (the old account's targets are no longer
    // current)
    super::epic_managed::stop_in_background();
    cancel_active();
    with(|e| {
        e.state = None;
        e.state_context = None;
        e.cached = None;
        e.first_link_pending = false;
        e.sync = SyncState::idle(auth_context().map(|c| c.user_id));
    });
    let context = auth_context();
    emit(context.as_ref(), None);
    if context.is_some() {
        get_connection(None);
    }
}

// ---- the connection ------------------------------------------------------

struct QueryResult {
    stored: Result<Option<Stored>, EpicError>,
    remote: Result<Option<Connection>, EpicError>,
    applied: Result<Option<Stored>, EpicError>,
    cleaned: bool,
    /// The link change failed (the managed stop's cleanup-failed)
    changed: Result<(), EpicError>,
}

/// The stored link and GET /profile/integrations/epic, then the store and
/// the imports follow the server. `then` gets the state.
pub fn get_connection(then: Option<Then>) {
    let context = auth_context();
    let skip = context.is_none()
        || matches!(
            with(|e| e.operation.as_ref().map(|op| op.status)),
            Some("connecting" | "disconnecting")
        );
    if skip {
        let state = with(|e| snapshot(e, context.as_ref()));
        if let Some(then) = then {
            then(state);
        }
        return;
    }
    let context = context.expect("checked");
    let (Some(api), Some(db), Some(shared)) =
        (Some(crate::app::api()), Some(crate::app::db()), shared())
    else {
        return;
    };
    let revision = QUERY_REVISION.fetch_add(1, Ordering::SeqCst) + 1;
    let previous_cached = with(|e| {
        e.cached
            .as_ref()
            .filter(|c| c.context == context)
            .and_then(|c| c.connection.clone())
    });
    let last_public = with(|e| e.state.clone());
    let sync_cancel = with(|e| e.sync_op.as_ref().map(|op| op.cancel.clone()));
    let subscribed = has_subscription();
    let token = TOKENS.fetch_add(1, Ordering::SeqCst);
    if let Some(then) = then {
        THEN.with(|t| t.borrow_mut().insert(token, then));
    }
    std::thread::spawn(move || {
        let current =
            || is_auth_current(&context) && QUERY_REVISION.load(Ordering::SeqCst) == revision;
        let scope = context.scope();
        let stored = shared.provider.store.read(&scope);
        let remote = api
            .get(EPIC_ENDPOINT, &[], hydra_options())
            .map_err(|e| protocol::connection_error(&e))
            .and_then(|value| protocol::validate_connection(&value));
        let mut applied = Err(EpicError::cancelled());
        let mut cleaned = false;
        let mut changed = Ok(());
        if let Ok(connection) = &remote
            && current()
        {
            // The store follows the confirmed link.
            applied = match connection {
                Some(connection) => shared
                    .provider
                    .store
                    .cache_connection(&scope, connection, &current)
                    .map(Some),
                None => shared
                    .provider
                    .store
                    .remove(&scope, &current, None)
                    .map(|_| None),
            };
            let previous = match &stored {
                Ok(stored) => stored.as_ref().map(|s| s.connection.clone()),
                Err(_) => previous_cached,
            };
            match connection_changed(
                &api,
                &db,
                &context,
                previous.as_ref(),
                connection.as_ref(),
                last_public.as_ref(),
                sync_cancel.as_ref(),
                subscribed,
                &current,
            ) {
                Ok(merged) => cleaned = merged,
                Err(error) => changed = Err(error),
            }
        }
        let result = QueryResult {
            stored,
            remote,
            applied,
            cleaned,
            changed,
        };
        crate::ui_thread::invoke(move |_| {
            let state = finish_query(&context, revision, result);
            if let Some(then) = THEN.with(|t| t.borrow_mut().remove(&token)) {
                then(state);
            }
        });
    });
}

/// A link that changed drops the old imports; stale imports go either way;
/// a change merges the remote library. When the managed stop fails
/// (`cleanup-failed`) nothing is cleared or merged and the error goes to the
/// caller.
#[allow(clippy::too_many_arguments)]
fn connection_changed(
    api: &HydraApi,
    db: &Db,
    context: &AuthContext,
    previous: Option<&Connection>,
    next: Option<&Connection>,
    last_public: Option<&PublicState>,
    sync_cancel: Option<&Cancel>,
    subscribed: bool,
    current: &(dyn Fn() -> bool + Sync),
) -> Result<bool, EpicError> {
    if !current() {
        return Ok(false);
    }
    let moved = |c: &Connection| next.is_none_or(|n| n.connection_id != c.connection_id);
    let transitioned = previous.is_some_and(moved)
        || last_public.is_some_and(|s| {
            s.hydra_user_id.as_deref() == Some(context.user_id.as_str())
                && s.connected().is_some_and(moved)
        });
    if transitioned {
        if let Some(cancel) = sync_cancel {
            cancel.cancel();
        }
        // the managed installs stop first (this runs on a worker)
        super::epic_managed::stop_blocking().map_err(|e| EpicError::new(&e))?;
        if let Some(previous) = previous {
            imports::clear_imports(
                db,
                Some((&context.environment, &context.user_id)),
                Some(&previous.connection_id),
                false,
                current,
            );
        }
    }
    let link = match next {
        Some(connection) => LinkFilter::Only(&connection.connection_id),
        None => LinkFilter::None,
    };
    let cleaned = imports::clear_stale_imports(db, Some(context), link, current);
    if transitioned || cleaned > 0 {
        let _ = merge_library(
            api,
            db,
            &context.environment,
            &context.user_id,
            subscribed,
            None,
            current,
            None,
        );
        return Ok(true);
    }
    Ok(false)
}

/// The remote library merge for the Epic flows (`hydra-core::library_sync`,
/// the same merge the sign-in and startup syncs run). False when it stopped
/// early.
#[allow(clippy::too_many_arguments)]
fn merge_library(
    api: &HydraApi,
    db: &Db,
    environment: &str,
    user_id: &str,
    subscribed: bool,
    epic_connection_id: Option<&str>,
    current: &(dyn Fn() -> bool + Sync),
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> bool {
    let ctx = hydra_core::library_sync::MergeContext {
        can_reconcile_custom_artwork: subscribed,
        auth: Some(hydra_core::library::AuthContext {
            environment: environment.to_string(),
            user_id: user_id.to_string(),
        }),
        current,
        progress,
        epic_connection_id,
    };
    match hydra_core::library_sync::merge_with_remote_games(db, api, &ctx) {
        Ok(_) => true,
        Err(error) => {
            log::error!("epic: library merge stopped: {error}");
            false
        }
    }
}

fn finish_query(context: &AuthContext, revision: u64, result: QueryResult) -> PublicState {
    let current = is_auth_current(context) && QUERY_REVISION.load(Ordering::SeqCst) == revision;
    if !current {
        return with(|e| snapshot(e, auth_context().as_ref()));
    }
    // the cache takes the stored link
    with(|e| match &result.stored {
        Ok(stored) => e.cached = Some(Cached::from_stored(context, stored.as_ref())),
        Err(error) => {
            let connection = e
                .cached
                .as_ref()
                .filter(|c| &c.context == context)
                .and_then(|c| c.connection.clone());
            e.cached = Some(Cached {
                context: context.clone(),
                connection,
                session_state: SessionState::Unavailable,
                refresh_expires_at: None,
                error: Some(error.0.clone()),
            });
        }
    });
    if result.cleaned {
        crate::ui_thread::invoke(crate::shell::reload_library);
    }
    match result.remote {
        Err(error) => {
            let mut state = with(|e| snapshot(e, Some(context)));
            state.confirmed = false;
            state.error = Some(error.0);
            publish(state.clone(), Some(context.clone()));
            state
        }
        Ok(connection) => {
            let error = match &result.applied {
                Ok(stored) => {
                    with(|e| e.cached = Some(Cached::from_stored(context, stored.as_ref())));
                    None
                }
                Err(error) => {
                    with(|e| {
                        e.cached = Some(Cached {
                            context: context.clone(),
                            connection: connection.clone(),
                            session_state: SessionState::Unavailable,
                            refresh_expires_at: None,
                            error: Some(error.0.clone()),
                        })
                    });
                    Some(error.0.clone())
                }
            };
            // the link change failed: the state shows it, unconfirmed
            if let Err(error) = result.changed {
                let mut state = with(|e| snapshot(e, Some(context)));
                state.confirmed = false;
                state.error = Some(error.0);
                publish(state.clone(), Some(context.clone()));
                return state;
            }
            remote_state(context, connection, error)
        }
    }
}

/// The server's link, confirmed.
fn remote_state(
    context: &AuthContext,
    connection: Option<Connection>,
    error: Option<String>,
) -> PublicState {
    let mut state = with(|e| snapshot(e, Some(context)));
    state.connection = Some(connection);
    state.confirmed = true;
    match error {
        Some(error) => {
            state.error = Some(error);
            state.session_state = SessionState::Unavailable;
        }
        None => state.error = None,
    }
    QUERY_REVISION.fetch_add(1, Ordering::SeqCst);
    publish(state.clone(), Some(context.clone()));
    state
}

fn has_subscription() -> bool {
    super::library_sync::has_active_subscription()
}

// ---- sign-in (window → auth --code → POST) -------------------------------

/// An operation's result as the card handles it.
pub type OperationResult = Result<(), String>;

fn operation_active(id: &str) -> bool {
    with(|e| {
        e.operation
            .as_ref()
            .is_some_and(|op| op.id == id && !op.cancelled && is_auth_current(&op.context))
    })
}

/// The login window opens once the link and Legendary check out.
pub fn start_auth(done: impl FnOnce(OperationResult) + 'static) {
    invalidate_sync();
    // the managed installs stop first (the sign-in replaces the session)
    super::epic_managed::stop_in_background();
    if with(|e| e.operation.is_some()) {
        return done(Err("operation-in-progress".into()));
    }
    let Some(context) = auth_context() else {
        return done(Err("hydra-auth-required".into()));
    };
    if let Some(reason) = availability() {
        if dry_run() && legendary_reason(Some(&reason)) {
            eprintln!("[epic] dry run: Legendary {reason}, opening the Epic sign-in without it");
        } else {
            return done(Err(reason));
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = Cancel::new();
    with(|e| {
        e.operation = Some(Operation {
            id: id.clone(),
            context: context.clone(),
            cancel: cancel.clone(),
            status: "awaiting-login",
            cancelled: false,
            runner: None,
            task: false,
            finished: false,
        })
    });
    register_done(&id, done);
    // a fresh connection read, the Legendary check and the runner's folder
    let prepared_id = id.clone();
    get_connection(Some(Box::new(move |state: PublicState| {
        if !operation_active(&prepared_id) {
            return finish_operation(&prepared_id, Some("operation-cancelled"));
        }
        if !state.confirmed || state.error.is_some() {
            let error = state.error.unwrap_or_else(|| "api-unavailable".into());
            return finish_operation(&prepared_id, Some(&error));
        }
        let Some(shared) = shared() else { return };
        let worker_cancel = cancel.clone();
        std::thread::spawn(move || {
            let runner = match legendary::check_binary() {
                Ok(binary) => {
                    AuthRunner::create(&binary, &shared.user_data, &worker_cancel).map(Some)
                }
                Err(error) if dry_run() && legendary_reason(Some(error.code())) => Ok(None),
                Err(error) => Err(error),
            };
            crate::ui_thread::invoke(move |_| {
                let runner = match runner {
                    Ok(runner) => runner.map(Arc::new),
                    Err(error) => return finish_operation(&prepared_id, Some(&error.0)),
                };
                if !operation_active(&prepared_id) {
                    if let Some(runner) = &runner {
                        let _ = runner.cleanup();
                    }
                    return finish_operation(&prepared_id, Some("operation-cancelled"));
                }
                if let Some(runner) = runner {
                    with(|e| {
                        if let Some(op) = e.operation.as_mut() {
                            op.runner = Some(runner);
                        }
                    });
                }
                // the window reports a failed open as Failed("auth-failed")
                let window_id = prepared_id.clone();
                crate::ui_thread::invoke(move |cx| {
                    window::open(
                        &window_id,
                        |operation, outcome, _| match outcome {
                            Outcome::Code(code) => complete_auth(&operation, code),
                            Outcome::Cancelled => cancel_auth(&operation, |_| {}),
                            Outcome::Failed(error) => fail_window(&operation, error),
                        },
                        cx,
                    )
                });
                emit(Some(&context), None);
                resolve_done(&prepared_id, Ok(()));
            });
        });
    })));
}

/// The sign-in window failed: the operation ends with `error`.
fn fail_window(id: &str, error: &'static str) {
    if !operation_active(id) || with(|e| e.operation.as_ref().is_some_and(|op| op.task)) {
        return;
    }
    with(|e| {
        if let Some(op) = e.operation.as_mut() {
            op.cancelled = true;
            op.cancel.cancel();
        }
    });
    window::close_soon();
    finish_operation(id, Some(error));
}

/// `auth --code`, then POST the account, then save the session.
fn complete_auth(id: &str, code: String) {
    if !operation_active(id) {
        return;
    }
    let Ok(code) = protocol::validate_authorization_code(&code) else {
        return fail_window(id, "invalid-response");
    };
    let (context, cancel, runner) = match with(|e| {
        e.operation.as_mut().map(|op| {
            op.status = "authenticating";
            op.task = true;
            (op.context.clone(), op.cancel.clone(), op.runner.clone())
        })
    }) {
        Some(parts) => parts,
        None => return,
    };
    window::close_soon();
    emit(Some(&context), None);
    let Some(runner) = runner else {
        if dry_run() {
            eprintln!("[epic] dry run: skipped legendary auth --code");
            return finish_operation(id, Some(hydra_epic::runtime::DRY_RUN_ERROR));
        }
        return finish_operation(id, Some("auth-failed"));
    };
    let id = id.to_string();
    std::thread::spawn(move || {
        let bundle = runner.authenticate(&code, &cancel);
        crate::ui_thread::invoke(move |_| {
            let bundle = match bundle {
                Ok(bundle) => bundle,
                Err(error) => return finish_operation(&id, Some(&error.0)),
            };
            if !operation_active(&id) {
                return finish_operation(&id, Some("operation-cancelled"));
            }
            let account = match connect_payload(&bundle.user) {
                Ok(account) => account,
                Err(error) => return finish_operation(&id, Some(&error.0)),
            };
            let linked = with(|e| e.state.as_ref().and_then(|s| s.connected().cloned()));
            if linked.is_some_and(|l| l.epic_account_id != account["epicAccountId"]) {
                return finish_operation(&id, Some("different-account"));
            }
            with(|e| {
                if let Some(op) = e.operation.as_mut() {
                    op.status = "connecting";
                }
            });
            QUERY_REVISION.fetch_add(1, Ordering::SeqCst);
            emit(Some(&context), None);
            connect(id, context, cancel, runner, bundle, account);
        });
    });
}

/// The account to POST, from Legendary's user: its id, display name and
/// access token, checked.
fn connect_payload(user: &Value) -> Result<Value, EpicError> {
    let account = user
        .get("account_id")
        .and_then(Value::as_str)
        .filter(|a| a.len() == 32 && a.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| EpicError::new("invalid-response"))?
        .to_ascii_lowercase();
    let display = user
        .get("displayName")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if display.is_empty() || display.encode_utf16().count() > protocol::EPIC_DISPLAY_NAME_MAX_LENGTH
    {
        return Err(EpicError::new("invalid-account-data"));
    }
    let token = user
        .get("access_token")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let expires = user
        .get("expires_at")
        .and_then(Value::as_str)
        .and_then(hydra_epic::time::parse_ms);
    if token.is_empty()
        || token.len() > protocol::EPIC_ACCESS_TOKEN_MAX_LENGTH
        || token.bytes().any(|b| !(0x21..=0x7e).contains(&b))
        || expires.is_none_or(|at| at <= now_ms())
    {
        return Err(EpicError::new("auth-failed"));
    }
    Ok(json!({ "epicAccountId": account, "displayName": display, "accessToken": token }))
}

/// The link's POST (reconciled with a GET when the answer is lost), then
/// the session is saved for the confirmed link.
fn connect(
    id: String,
    context: AuthContext,
    cancel: Cancel,
    runner: Arc<AuthRunner>,
    bundle: Bundle,
    account: Value,
) {
    let (Some(api), Some(shared)) = (Some(crate::app::api()), shared()) else {
        return;
    };
    let account_id = account["epicAccountId"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    std::thread::spawn(move || {
        let posted = write_guard("POST /profile/integrations/epic")
            .and_then(|()| api.post(EPIC_ENDPOINT, &account, hydra_options()));
        let confirmed: Result<Connection, EpicError> = match posted {
            Ok(value) => protocol::validate_connection(&value).and_then(|c| {
                c.filter(|c| c.epic_account_id == account_id)
                    .ok_or_else(|| EpicError::new("invalid-response"))
            }),
            Err(error) => {
                let cause = protocol::connection_error(&error);
                if cause.is("different-account") || cause.is("stale-connection") {
                    Err(cause)
                } else if protocol::has_http_response(&error)
                    || !(cause.is("network") || cause.is("timeout") || cause.is("invalid-response"))
                {
                    Err(cause)
                } else {
                    // The POST may have committed before its answer was lost.
                    match api
                        .get(EPIC_ENDPOINT, &[], hydra_options())
                        .map_err(|e| protocol::connection_error(&e))
                        .and_then(|v| protocol::validate_connection(&v))
                    {
                        Ok(Some(c)) if c.epic_account_id == account_id => Ok(c),
                        _ => Err(cause),
                    }
                }
            }
        };
        let cleanup = runner.cleanup();
        let saved = confirmed.as_ref().ok().map(|connection| {
            let current = || is_auth_current(&context) && !cancel.is_cancelled();
            cleanup.clone().and_then(|()| {
                shared
                    .provider
                    .store
                    .save(&context.scope(), connection, &bundle, &current)
            })
        });
        crate::ui_thread::invoke(move |_| {
            let connection = match confirmed {
                Ok(connection) => connection,
                Err(error) => {
                    if error.is("different-account") || error.is("stale-connection") {
                        // The server's current link wins.
                        get_connection(None);
                    }
                    return finish_operation(&id, Some(&error.0));
                }
            };
            if !operation_active(&id) {
                return finish_operation(&id, Some("operation-cancelled"));
            }
            // The server link is real even if local persistence fails.
            remote_state(&context, Some(connection.clone()), None);
            match saved.expect("confirmed") {
                Ok(stored) => {
                    with(|e| {
                        e.cached = Some(Cached::from_stored(&context, Some(&stored)));
                        if let Some(op) = e.operation.as_mut() {
                            op.finished = true;
                        }
                        e.operation = None;
                    });
                    let mut state = with(|e| snapshot(e, Some(&context)));
                    state.connection = Some(Some(connection));
                    state.confirmed = true;
                    state.error = None;
                    publish(state, Some(context.clone()));
                }
                Err(error) => {
                    let code = error.0.clone();
                    if code == "persistence-failed" || code == "cleanup-failed" {
                        with(|e| {
                            e.cached = Some(Cached {
                                context: context.clone(),
                                connection: Some(connection),
                                session_state: SessionState::Unavailable,
                                refresh_expires_at: None,
                                error: Some(code.clone()),
                            })
                        });
                    }
                    finish_operation(&id, Some(&code));
                }
            }
        });
    });
}

/// The operation ends: cleanup, release, publish.
fn finish_operation(id: &str, error: Option<&str>) {
    let operation = with(|e| {
        if e.operation.as_ref().is_some_and(|op| op.id == id) {
            e.operation.take()
        } else {
            None
        }
    });
    let Some(operation) = operation else {
        resolve_done(id, error.map_or(Ok(()), |e| Err(e.to_string())));
        return;
    };
    window::close_soon();
    let runner = operation.runner.clone();
    let context = operation.context.clone();
    let error = error.map(str::to_string);
    let id = id.to_string();
    std::thread::spawn(move || {
        let cleanup_failed = runner.is_some_and(|r| r.cleanup().is_err());
        crate::ui_thread::invoke(move |_| {
            let code = if cleanup_failed {
                Some("cleanup-failed".to_string())
            } else {
                error
            };
            if is_auth_current(&context) {
                with(|e| {
                    if let Some(state) = e.state.as_mut() {
                        state.error = None;
                    }
                });
                emit(Some(&context), code.as_deref());
            }
            resolve_done(&id, code.map_or(Ok(()), Err));
        });
    });
}

/// Cancels the running operation.
fn cancel_active() {
    let id = with(|e| {
        e.operation.as_mut().map(|op| {
            op.cancelled = true;
            op.cancel.cancel();
            op.id.clone()
        })
    });
    QUERY_REVISION.fetch_add(1, Ordering::SeqCst);
    window::close_soon();
    if let Some(id) = id {
        let running = with(|e| e.operation.as_ref().is_some_and(|op| op.task));
        // A running task finishes on its own and reports the cancel.
        if !running {
            finish_operation(&id, Some("operation-cancelled"));
        }
    }
}

/// Cancels the sign-in with this operation id.
pub fn cancel_auth(id: &str, done: impl FnOnce(OperationResult) + 'static) {
    let matches = with(|e| {
        e.operation
            .as_ref()
            .is_some_and(|op| op.id == id && is_auth_current(&op.context))
    });
    if !matches {
        return done(Err("invalid-operation".into()));
    }
    cancel_active();
    done(Ok(()));
}

/// The running sign-in's id (the card's Cancel).
pub fn operation_id() -> Option<String> {
    with(|e| e.operation.as_ref().map(|op| op.id.clone()))
}

// ---- disconnect ----------------------------------------------------------

/// DELETE /profile/integrations/epic?connectionId=, then the local link,
/// session and imports go.
pub fn disconnect(connection_id: String, done: impl FnOnce(OperationResult) + 'static) {
    invalidate_sync();
    let Some(context) = auth_context() else {
        return done(Err("hydra-auth-required".into()));
    };
    if !protocol::is_connection_id(&connection_id) {
        return done(Err("stale-connection".into()));
    }
    if with(|e| e.operation.as_ref().map(|op| op.status)) == Some("disconnecting") {
        return done(Err("operation-in-progress".into()));
    }
    cancel_active();
    if with(|e| e.operation.is_some()) {
        return done(Err("operation-in-progress".into()));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = Cancel::new();
    with(|e| {
        e.operation = Some(Operation {
            id: id.clone(),
            context: context.clone(),
            cancel: cancel.clone(),
            status: "disconnecting",
            cancelled: false,
            runner: None,
            task: true,
            finished: false,
        })
    });
    register_done(&id, done);
    QUERY_REVISION.fetch_add(1, Ordering::SeqCst);
    emit(Some(&context), None);
    let cached = with(|e| snapshot(e, Some(&context)).connected().cloned());
    if cached.is_some_and(|c| c.connection_id != connection_id) {
        return finish_operation(&id, Some("stale-connection"));
    }
    let (Some(api), Some(db), Some(shared)) =
        (Some(crate::app::api()), Some(crate::app::db()), shared())
    else {
        return;
    };
    let last_public = with(|e| e.state.clone());
    let subscribed = has_subscription();
    std::thread::spawn(move || {
        // The managed installs stop before the DELETE; when that fails (the
        // credentials cleanup failed) nothing is unlinked and the card shows
        // its network error
        if super::epic_managed::stop_blocking().is_err() {
            crate::ui_thread::invoke(move |_| {
                get_connection(None);
                finish_operation(&id, Some("network"));
            });
            return;
        }
        let current = || is_auth_current(&context) && !cancel.is_cancelled();
        let path = format!("{EPIC_ENDPOINT}?connectionId={}", encode(&connection_id));
        let deleted = write_guard("DELETE /profile/integrations/epic")
            .and_then(|()| api.delete(&path, hydra_options()).map(|_| ()));
        let outcome: Result<(), EpicError> = match deleted {
            Ok(()) => Ok(()),
            Err(error) => {
                // a lost or refused answer: the server's link decides
                let cause = protocol::connection_error(&error);
                let stale = cause.is("account-in-use")
                    || cause.is("stale-connection")
                    || cause.is("different-account");
                if !stale
                    && (protocol::has_http_response(&error)
                        || !(cause.is("network") || cause.is("timeout")))
                {
                    Err(cause)
                } else {
                    match api
                        .get(EPIC_ENDPOINT, &[], hydra_options())
                        .map_err(|e| protocol::connection_error(&e))
                        .and_then(|v| protocol::validate_connection(&v))
                    {
                        Ok(None) if !stale => Ok(()),
                        Ok(Some(latest)) if !stale => {
                            Err(EpicError::new(if latest.connection_id == connection_id {
                                cause.code()
                            } else {
                                "stale-connection"
                            }))
                        }
                        Ok(_) => Err(EpicError::new("stale-connection")),
                        Err(error) => Err(error),
                    }
                }
            }
        };
        let mut removed = Err(EpicError::cancelled());
        let mut previous = None;
        let mut changed = Ok(false);
        if outcome.is_ok() && current() {
            let scope = context.scope();
            previous = shared
                .provider
                .store
                .read(&scope)
                .ok()
                .flatten()
                .map(|s| s.connection);
            removed = shared
                .provider
                .store
                .remove(&scope, &current, Some(&connection_id));
            changed = connection_changed(
                &api,
                &db,
                &context,
                previous.as_ref(),
                None,
                last_public.as_ref(),
                None,
                subscribed,
                &current,
            );
        }
        crate::ui_thread::invoke(move |_| {
            let _ = previous;
            match outcome {
                Err(error) => {
                    get_connection(None);
                    finish_operation(&id, Some(&error.0));
                }
                Ok(()) => {
                    with(|e| e.cached = Some(Cached::from_stored(&context, None)));
                    let store_error = removed.err().map(|e| e.0);
                    if let Some(error) = &store_error {
                        with(|e| {
                            if let Some(cached) = e.cached.as_mut() {
                                cached.session_state = SessionState::Unavailable;
                                cached.error = Some(error.clone());
                            }
                        });
                    }
                    // the store's error, else the link change's
                    let error = store_error.or(changed.err().map(|e| e.0));
                    remote_state(&context, None, error.clone());
                    crate::ui_thread::invoke(crate::shell::reload_library);
                    finish_operation(&id, error.as_deref());
                }
            }
        });
    });
}

// ---- the library sync ----------------------------------------------------

fn journal_key(context: &Context) -> String {
    orchestrator::journal_key(context)
}

/// The orchestrator's dependencies over the real services.
struct Deps {
    shared: Arc<Shared>,
    api: Arc<HydraApi>,
    db: Arc<Db>,
    context: Context,
    subscribed: bool,
}

impl Deps {
    fn current(&self) -> bool {
        sync_current(&self.context)
    }

    fn options(&self) -> Options {
        hydra_options()
    }
}

impl orchestrator::Dependencies for Deps {
    fn current(&self) -> bool {
        Deps::current(self)
    }

    fn library(&self, cancel: &Cancel) -> hydra_epic::error::Result<Vec<SnapshotGame>> {
        let current = || self.current();
        self.shared
            .provider
            .use_runner(&self.context, cancel, &current, |runner, save| {
                let platforms = runner.library(cancel, save)?;
                library::normalize_library(&platforms, &mut |diagnostic| {
                    log::error!("[epic] Epic library validation failed: {diagnostic:?}");
                })
            })
    }

    fn playtime(
        &self,
        cancel: &Cancel,
        fresh: bool,
    ) -> hydra_epic::error::Result<std::collections::HashMap<String, i64>> {
        let current = || self.current();
        self.shared.playtime.get(
            &self.shared.provider,
            &self.context,
            cancel,
            &current,
            fresh,
        )
    }

    fn achievements(
        &self,
        games: Vec<SnapshotGame>,
        cancel: &Cancel,
        progress: &(dyn Fn(usize, usize) + Sync),
        budget: Duration,
    ) -> hydra_epic::error::Result<(Vec<SnapshotGame>, bool)> {
        let key = format!("{}:achievementPending", journal_key(&self.context));
        let pending: Vec<String> = self.db.get(&key).unwrap_or_default();
        let current = || self.current();
        let targets = |object_ids: &[String], _cancel: &Cancel| {
            let body = json!({
                "connectionId": self.context.connection.connection_id,
                "objectIds": object_ids,
            });
            let value = self
                .api
                .post(
                    &format!("{EPIC_ENDPOINT}/achievement-targets"),
                    &body,
                    self.options(),
                )
                .map_err(|e| protocol::sync_http_error(&e))?;
            sources::parse_achievement_targets(&value, object_ids)
        };
        let mut result = sources::collect_achievements(
            &self.shared.provider,
            &self.context,
            &games,
            cancel,
            &current,
            &targets,
            &pending,
            progress,
            budget,
        )?;
        if !self.current() || cancel.is_cancelled() {
            return Err(EpicError::cancelled());
        }
        if let Err(error) = build_chunks(&self.context.connection.connection_id, &result.games) {
            if !error.is("snapshot-too-large") {
                return Err(error);
            }
            for game in &mut result.games {
                game.achievements = Some(None);
            }
            build_chunks(&self.context.connection.connection_id, &result.games)?;
            result.pending_object_ids = result.games.iter().map(SnapshotGame::object_id).collect();
        }
        if self.current() {
            let _ = self.db.put(&key, &result.pending_object_ids);
        }
        Ok((result.games, result.requires_reconnect))
    }

    fn start(&self, trigger: &str, cancel: &Cancel) -> hydra_epic::error::Result<String> {
        let mut body = json!({
            "connectionId": self.context.connection.connection_id,
            "trigger": trigger,
        });
        if self.context.connection.achievements_snapshot_version {
            body["achievementSnapshotVersion"] = json!(1);
        }
        let started = write_guard("POST /profile/integrations/epic/sync").and_then(|()| {
            self.api
                .post(&format!("{EPIC_ENDPOINT}/sync"), &body, self.options())
        });
        let value = match started {
            Ok(value) => value,
            Err(error) => {
                if self.current() && !cancel.is_cancelled() {
                    let latest = self
                        .api
                        .get(EPIC_ENDPOINT, &[], self.options())
                        .ok()
                        .and_then(|v| protocol::validate_connection(&v).ok().flatten());
                    if self.current()
                        && latest.as_ref().is_some_and(|c| {
                            c.connection_id == self.context.connection.connection_id
                                && c.latest_sync_run
                                    .as_ref()
                                    .is_some_and(|r| r.status == "PENDING" || r.status == "RUNNING")
                        })
                    {
                        return Err(EpicError::new("sync-active"));
                    }
                }
                return Err(protocol::sync_http_error(&error));
            }
        };
        value
            .get("syncRunId")
            .and_then(Value::as_str)
            .filter(|id| protocol::is_run_id(id))
            .map(str::to_string)
            .ok_or_else(|| EpicError::new("invalid-response"))
    }

    fn run(&self, id: &str, _cancel: &Cancel) -> hydra_epic::error::Result<SyncRun> {
        let value = self
            .api
            .get(&format!("{EPIC_ENDPOINT}/sync/{id}"), &[], self.options())
            .map_err(|e| protocol::sync_http_error(&e))?;
        protocol::parse_sync_run(&value)
    }

    fn upload(
        &self,
        id: &str,
        index: usize,
        chunk: &Chunk,
        _cancel: &Cancel,
    ) -> hydra_epic::error::Result<()> {
        let body = serde_json::to_value(chunk).map_err(|_| EpicError::new("invalid-response"))?;
        write_guard("PUT …/snapshot/chunks")
            .and_then(|()| {
                self.api.put(
                    &format!("{EPIC_ENDPOINT}/sync/{id}/snapshot/chunks/{index}"),
                    &body,
                    self.options(),
                )
            })
            .map(|_| ())
            .map_err(|e| protocol::sync_http_error(&e))
    }

    fn commit(&self, id: &str, _cancel: &Cancel) -> hydra_epic::error::Result<()> {
        let body = json!({ "connectionId": self.context.connection.connection_id });
        write_guard("POST …/snapshot/commit")
            .and_then(|()| {
                self.api.post(
                    &format!("{EPIC_ENDPOINT}/sync/{id}/snapshot/commit"),
                    &body,
                    self.options(),
                )
            })
            .map(|_| ())
            .map_err(|e| protocol::sync_http_error(&e))
    }

    fn cancel_run(&self, id: &str, _cancel: &Cancel) -> hydra_epic::error::Result<()> {
        let path = format!(
            "{EPIC_ENDPOINT}/sync/{id}?connectionId={}",
            encode(&self.context.connection.connection_id)
        );
        write_guard("DELETE …/sync/:id")
            .and_then(|()| self.api.delete(&path, self.options()))
            .map(|_| ())
            .map_err(|e| protocol::sync_http_error(&e))
    }

    fn journal(&self) -> Option<Journal> {
        let key = journal_key(&self.context);
        let journal: Journal = self.db.get(&key)?;
        if protocol::is_legacy_run_id(&journal.sync_run_id) {
            if self.current() {
                let _ = self.db.delete(&key);
            }
            return None;
        }
        (protocol::is_run_id(&journal.sync_run_id) && journal.total_chunks.is_none_or(|n| n > 0))
            .then_some(journal)
    }

    fn save_journal(&self, journal: Option<&Journal>) -> hydra_epic::error::Result<()> {
        if !self.current() {
            return Err(EpicError::cancelled());
        }
        let key = journal_key(&self.context);
        match journal {
            Some(journal) => self.db.put(&key, journal),
            None => self.db.delete(&key),
        }
        .map_err(|_| EpicError::new("persistence-failed"))
    }

    fn merge(
        &self,
        progress: &(dyn Fn(usize, usize) + Sync),
        cancel: &Cancel,
    ) -> hydra_epic::error::Result<bool> {
        let current = || self.current() && !cancel.is_cancelled();
        let report = |processed: usize, total: usize| progress(processed, total);
        let merged = merge_library(
            &self.api,
            &self.db,
            &self.context.auth.environment,
            &self.context.auth.user_id,
            self.subscribed,
            Some(&self.context.connection.connection_id),
            &current,
            Some(&report),
        );
        if merged && !cancel.is_cancelled() {
            // a fresh connection read: lastSyncedAt and the latest run
            crate::ui_thread::invoke(|_| get_connection(None));
            if self.current() {
                // the Epic Games Store's installs show as installed
                super::epic_managed::schedule_store_import();
            }
        }
        Ok(merged)
    }

    fn emit(&self, state: SyncState) {
        crate::ui_thread::invoke(move |_| set_sync_state(state));
    }
}

fn set_sync_state(state: SyncState) {
    let user = auth_context().map(|c| c.user_id);
    if state.hydra_user_id != user {
        return;
    }
    with(|e| e.sync = state.clone());
    crate::pages::settings::integrations::on_epic_sync(&state);
}

/// Running work stops; cached sources go.
fn invalidate_sync() {
    if let Some(shared) = shared() {
        shared.playtime.clear_cache();
    }
    with_aliases(|a| a.clear());
    with(|e| {
        if let Some(op) = e.sync_op.as_ref() {
            op.cancel.cancel();
        }
    });
}

fn startup_key(context: &Context) -> String {
    json!([
        context.auth.environment,
        context.auth.user_id,
        context.auth.generation,
        context.connection.connection_id
    ])
    .to_string()
}

/// The confirmed link of the current account, after a fresh read.
fn capture(then: impl FnOnce(Result<Context, String>) + 'static) {
    let Some(auth) = auth_context() else {
        return then(Err("hydra-auth-required".into()));
    };
    get_connection(Some(Box::new(move |state: PublicState| {
        if !is_auth_current(&auth) || !state.confirmed {
            return then(Err("stale-connection".into()));
        }
        let Some(connection) = state.connected().cloned() else {
            return then(Err("stale-connection".into()));
        };
        if state.operation.is_some() {
            return then(Err("operation-in-progress".into()));
        }
        then(Ok(Context { auth, connection }))
    })));
}

/// The startup sync: once per account, generation and link.
fn sync_startup(first_link: bool) {
    // the startup sync (not the one right after the user links Epic)
    if !first_link
        && hydra_core::test_mode::skip("Epic startup sync (POST /profile/integrations/epic/sync)")
    {
        return;
    }
    capture(move |context| {
        let Ok(context) = context else { return };
        let key = startup_key(&context);
        if !with(|e| e.startup_attempted.insert(key)) {
            return;
        }
        start_sync_for(context, if first_link { "FIRST_LINK" } else { "STARTUP" });
    });
}

/// A new sign-in syncs again.
fn sync_authenticated(first_link: bool) {
    let Some(auth) = auth_context() else { return };
    let Some(connection) = state().and_then(|s| s.connected().cloned()) else {
        return;
    };
    if let Some(shared) = shared() {
        shared.playtime.clear_cache();
    }
    let key = startup_key(&Context {
        auth: auth.clone(),
        connection,
    });
    with(|e| {
        e.startup_attempted.remove(&key);
        if e.sync_op.is_none() {
            e.sync = SyncState::idle(Some(auth.user_id.clone()));
        }
    });
    crate::pages::settings::integrations::on_epic_sync(&sync_state());
    sync_startup(first_link);
}

/// The card's Sync. `on_rejected` gets the error when it can't start (a
/// stale connection, a failed capture), which the card shows as a network
/// error.
pub fn start_sync(connection_id: &str, on_rejected: impl FnOnce(String) + 'static) {
    if !protocol::is_connection_id(connection_id) {
        return on_rejected("stale-connection".into());
    }
    let expected = connection_id.to_string();
    capture(move |context| match context {
        Ok(context) if context.connection.connection_id == expected => {
            start_sync_for(context, "MANUAL")
        }
        Ok(_) => {
            log::info!("[epic] sync not started: stale connection");
            on_rejected("stale-connection".into());
        }
        Err(error) => {
            log::info!("[epic] sync not started: {error}");
            on_rejected(error);
        }
    });
}

/// The sync run: `orchestrator::execute` on a worker.
fn start_sync_for(context: Context, trigger: &'static str) {
    if with(|e| e.sync_preparing) {
        return;
    }
    if let Some(running) = with(|e| e.sync_op.as_ref().map(|op| op.context.clone())) {
        if sync_current(&running) {
            return;
        }
        invalidate_sync();
    }
    let (Some(api), Some(db), Some(shared)) =
        (Some(crate::app::api()), Some(crate::app::db()), shared())
    else {
        return;
    };
    if !sync_current(&context) {
        return;
    }
    let cancel = Cancel::new();
    with(|e| {
        e.sync_op = Some(SyncOp {
            context: context.clone(),
            cancel: cancel.clone(),
        })
    });
    set_sync_state(SyncState {
        status: "running",
        hydra_user_id: Some(context.auth.user_id.clone()),
        connection_id: Some(context.connection.connection_id.clone()),
        phase: Some(orchestrator::Phase::Starting),
        ..Default::default()
    });
    let deps = Deps {
        shared,
        api,
        db,
        context: context.clone(),
        subscribed: has_subscription(),
    };
    std::thread::spawn(move || {
        let finished = orchestrator::execute(&deps, &context, trigger, &cancel);
        crate::ui_thread::invoke(move |_| {
            with(|e| {
                if e.sync_op.as_ref().is_some_and(|op| op.context == context) {
                    e.sync_op = None;
                }
            });
            on_sync_finished(finished);
        });
    });
}

thread_local! {
    /// The per-game syncs in flight.
    static GAME_SYNCS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// An imported game's Epic playtime, refreshed when its page opens (after a
/// running full sync).
pub fn sync_game_on_game_page(object_id: &str) {
    if !library::is_epic_object_id(object_id) {
        return;
    }
    let object_id = object_id.to_string();
    capture(move |context| {
        let Ok(context) = context else { return };
        let key = json!([
            context.auth.environment,
            context.auth.user_id,
            context.auth.generation,
            context.connection.connection_id,
            object_id
        ])
        .to_string();
        if !GAME_SYNCS.with(|s| s.borrow_mut().insert(key.clone())) {
            return;
        }
        run_game_sync(context, object_id, key, false, None, Box::new(|_| {}));
    });
}

/// The Epic exit syncs' generation per game.
static EXIT_SYNCS: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());
static EXIT_GENERATION: AtomicU64 = AtomicU64::new(0);

fn exit_sync_current(object_id: &str, generation: u64) -> bool {
    EXIT_SYNCS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|(id, g)| id == object_id && *g == generation)
}

/// The game opened again: its exit syncs stop.
pub fn cancel_exit_sync(object_id: &str) {
    EXIT_SYNCS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(id, _)| id != object_id);
}

/// The game's Epic playtime 10 s after it closed (fresh), and again at 30 s
/// with the first result as `previous` (no PUT when Epic's number is the
/// same). Any thread.
pub fn schedule_exit_sync(object_id: &str) {
    if !library::is_epic_object_id(object_id) {
        return;
    }
    cancel_exit_sync(object_id);
    let generation = EXIT_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    EXIT_SYNCS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((object_id.to_string(), generation));
    let object_id = object_id.to_string();
    std::thread::spawn(move || {
        let (first_tx, first_rx) = std::sync::mpsc::channel::<Option<i64>>();
        std::thread::sleep(Duration::from_secs(10));
        if !exit_sync_current(&object_id, generation) {
            return;
        }
        exit_sync_now(
            &object_id,
            None,
            Box::new(move |seconds| {
                let _ = first_tx.send(seconds);
            }),
        );
        std::thread::sleep(Duration::from_secs(20));
        let previous = first_rx.recv().ok().flatten();
        if !exit_sync_current(&object_id, generation) {
            return;
        }
        let id = object_id.clone();
        exit_sync_now(
            &object_id,
            previous,
            Box::new(move |_| {
                EXIT_SYNCS
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .retain(|(i, g)| !(i == &id && *g == generation));
            }),
        );
    });
}

/// A fresh sync of the game from any thread (a confirmed playtime write).
pub fn sync_game_fresh(object_id: &str) {
    exit_sync_now(object_id, None, Box::new(|_| {}));
}

/// A fresh sync of the game from any thread, with the exit sync's
/// `previous` result.
fn exit_sync_now(
    object_id: &str,
    previous: Option<i64>,
    done: Box<dyn FnOnce(Option<i64>) + Send>,
) {
    let object_id = object_id.to_string();
    crate::ui_thread::invoke(move |_| {
        capture(move |context| {
            let Ok(context) = context else {
                done(None);
                return;
            };
            let key = json!([
                context.auth.environment,
                context.auth.user_id,
                context.auth.generation,
                context.connection.connection_id,
                object_id,
                "exit"
            ])
            .to_string();
            GAME_SYNCS.with(|s| s.borrow_mut().insert(key.clone()));
            run_game_sync(context, object_id, key, true, previous, done);
        });
    });
}

/// Waits for a running full sync, then syncs the game on a worker.
fn run_game_sync(
    context: Context,
    object_id: String,
    key: String,
    fresh: bool,
    previous: Option<i64>,
    done: Box<dyn FnOnce(Option<i64>) + Send>,
) {
    if hydra_core::test_mode::skip("Epic game sync (PUT /profile/integrations/epic/games/{id})") {
        let _ = (context, object_id, key, fresh);
        done(previous);
        return;
    }
    if with(|e| e.sync_preparing || e.sync_op.is_some()) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            crate::ui_thread::invoke(move |_| {
                run_game_sync(context, object_id, key, fresh, previous, done)
            });
        });
        return;
    }
    let (api, db) = (crate::app::api(), crate::app::db());
    let Some(shared) = shared() else {
        GAME_SYNCS.with(|s| s.borrow_mut().remove(&key));
        done(None);
        return;
    };
    std::thread::spawn(move || {
        let cancel = Cancel::new().with_timeout(hydra_epic::runner::EPIC_SYNC_TIMEOUT);
        let (changed, seconds) = sync_game_blocking(
            &api, &db, &shared, &context, &object_id, &cancel, fresh, previous,
        )
        .unwrap_or_else(|error| {
            log::info!("[epic] game sync {object_id}: {error}");
            (false, None)
        });
        done(seconds);
        crate::ui_thread::invoke(move |cx| {
            GAME_SYNCS.with(|s| s.borrow_mut().remove(&key));
            if changed {
                crate::shell::reload_library(cx);
            }
        });
    });
}

/// The account's copy, when it is this link's import.
fn own_game(
    api: &HydraApi,
    context: &Context,
    object_id: &str,
) -> Result<Option<(Value, Vec<String>)>, String> {
    own_game_value(api, context, object_id).map_err(|e| e.0)
}

fn own_game_value(
    api: &HydraApi,
    context: &Context,
    object_id: &str,
) -> Result<Option<(Value, Vec<String>)>, EpicError> {
    let result = own_game_request(api, object_id).map_err(|e| protocol::connection_error(&e))?;
    Ok(own_game_checked(result, context, object_id))
}

/// `GET /profile/games/epic/:objectId`
fn own_game_request(api: &HydraApi, object_id: &str) -> Result<Value, ApiError> {
    api.get(
        &format!("/profile/games/epic/{}", encode(object_id)),
        &[],
        hydra_options(),
    )
}

/// The checks on `own_game_request`'s answer; a valid one is remembered
/// (aliases).
fn own_game_checked(
    result: Value,
    context: &Context,
    object_id: &str,
) -> Option<(Value, Vec<String>)> {
    let import = result.get("epicImport");
    let artifact_ids: Vec<String> = import
        .and_then(|i| i.get("artifactIds"))
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .map(|id| id.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    let valid = sync_current(context)
        && result.get("shop").and_then(Value::as_str) == Some("epic")
        && result.get("objectId").and_then(Value::as_str) == Some(object_id)
        && result.get("hasActiveEpicImport").and_then(Value::as_bool) == Some(true)
        && import
            .and_then(|i| i.get("connectionId"))
            .and_then(Value::as_str)
            == Some(context.connection.connection_id.as_str())
        && !artifact_ids.is_empty()
        && artifact_ids.iter().all(|id| !id.is_empty());
    if valid {
        with_aliases(|a| {
            a.insert(
                object_id.to_string(),
                (context.clone(), artifact_ids.clone()),
            )
        });
    }
    valid.then_some((result, artifact_ids))
}

/// Each game's artifact ids from its last valid answer, with the link they
/// came under.
type Aliases = std::collections::HashMap<String, (Context, Vec<String>)>;
static ALIASES: Mutex<Option<Aliases>> = Mutex::new(None);

fn with_aliases<R>(f: impl FnOnce(&mut Aliases) -> R) -> R {
    let mut aliases = ALIASES.lock().unwrap_or_else(|e| e.into_inner());
    f(aliases.get_or_insert_with(Default::default))
}

// ---- the playtime policy of Epic sessions Hydra didn't launch -----------

/// The API client, captured by `init` on the UI thread.
static WATCHER_API: OnceLock<Arc<HydraApi>> = OnceLock::new();

/// How long a session's policy waits for the import lookup.
const IMPORT_LOOKUP_TIMEOUT: Duration = Duration::from_secs(3);

/// (count Hydra's playtime, sync Epic's playtime on exit).
pub fn playtime_policy(
    active_import: bool,
    confirmed_install: bool,
    enable_hydra: bool,
) -> (bool, bool) {
    (
        !active_import || !confirmed_install || enable_hydra,
        active_import && confirmed_install,
    )
}

/// The policy for an Epic game whose process the watcher matched outside a
/// managed launch: an executable of a verified install of the link's import
/// counts no Hydra playtime (unless "Hydra playtime" is on) and syncs Epic's
/// playtime after it closes. Blocks the watcher's thread up to 3 s; then
/// Hydra's policy.
pub(crate) fn session_policy(game: &serde_json::Map<String, Value>, matched: &str) -> (bool, bool) {
    let enable = game
        .get("enableHydraPlaytimeTracking")
        .and_then(Value::as_bool)
        == Some(true);
    let fallback = playtime_policy(false, false, enable);
    let cancel = Cancel::new();
    let (sender, receiver) = std::sync::mpsc::channel();
    let (game, matched, worker_cancel) = (game.clone(), matched.to_string(), cancel.clone());
    let spawned = std::thread::Builder::new()
        .name("epic-session-policy".into())
        .spawn(move || {
            let _ = sender.send(resolve_session_policy(&game, &matched, &worker_cancel));
        });
    let policy = match spawned {
        Ok(_) => receiver
            .recv_timeout(IMPORT_LOOKUP_TIMEOUT)
            .unwrap_or(fallback),
        Err(_) => fallback,
    };
    cancel.cancel();
    policy
}

/// The lookup behind [`session_policy`]: the link's import, then whether
/// `matched` is one of its install's executables.
fn resolve_session_policy(
    game: &serde_json::Map<String, Value>,
    matched: &str,
    cancel: &Cancel,
) -> (bool, bool) {
    let enable = game
        .get("enableHydraPlaytimeTracking")
        .and_then(Value::as_bool)
        == Some(true);
    let object_id = game
        .get("objectId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // the confirmed link, without a fresh read
    let link = LINK.lock().ok().and_then(|l| l.clone());
    let context = auth_context().zip(link).and_then(|(auth, link)| {
        let connection = link.connection.filter(|_| link.confirmed)?;
        Some(Context { auth, connection })
    });
    let (mut active, mut confirmed) = (false, false);
    if let Some(context) = context.as_ref().filter(|c| {
        imports::matches_scope(
            game,
            &c.auth.environment,
            &c.auth.user_id,
            Some(&c.connection.connection_id),
        )
    }) {
        let Some(api) = WATCHER_API.get() else {
            return playtime_policy(false, false, enable);
        };
        let artifacts = match own_game_request(api, object_id) {
            Ok(result) => {
                let owned = own_game_checked(result, context, object_id).map(|(_, ids)| ids);
                active = owned.is_some();
                owned
            }
            Err(ApiError::Status { status: 404, .. }) => None,
            // the last good answer under this link
            Err(_) => with_aliases(|a| a.get(object_id).cloned())
                .filter(|(cached, _)| sync_current(cached))
                .map(|(_, ids)| {
                    active = game.get("hasActiveEpicImport").and_then(Value::as_bool) == Some(true);
                    ids
                }),
        };
        if active && let Some(artifacts) = artifacts {
            confirmed = is_import_executable(game, context, &artifacts, matched, cancel);
        }
    }
    playtime_policy(
        active && context.as_ref().is_some_and(sync_current),
        confirmed && !cancel.is_cancelled(),
        enable,
    )
}

/// `matched` is an executable of the import's install, with Hydra's own
/// workspace of the game when its install belongs to this account and
/// link.
fn is_import_executable(
    game: &serde_json::Map<String, Value>,
    context: &Context,
    artifacts: &[String],
    matched: &str,
    cancel: &Cancel,
) -> bool {
    use hydra_epic::attribution::{Roots, is_install_executable};
    let object_id = game
        .get("objectId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let installation = game.get("epicInstallation").filter(|i| i.is_object());
    let workspace = installation.and_then(|i| {
        let owner = hydra_epic::installation::parse_owner(i.get("owner"))?;
        if owner != context.auth.owner(&context.connection) {
            return None;
        }
        let user_data = shared()?.user_data.clone();
        Some(managed::workspace_path(
            &user_data,
            &owner,
            i.get("artifactId")?.as_str()?,
            i.get("platform")?.as_str()?,
        ))
    });
    let env = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let roots = Roots {
        legendary_config: env("LEGENDARY_CONFIG_PATH"),
        // HYDRA_EPIC_STORE_PATH: the store fixture stands in for %PROGRAMDATA%
        program_data: env("HYDRA_EPIC_STORE_PATH").or_else(|| env("PROGRAMDATA")),
    };
    let prefix = game
        .get("winePrefixPath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from);
    is_install_executable(
        object_id,
        artifacts,
        Path::new(matched),
        prefix.as_deref(),
        cancel,
        workspace.as_slice(),
        &roots,
    )
}

/// A game sync's work: the Epic playtime up to Hydra when it changed, then
/// the account's copy merged into the local game. Returns whether the
/// local game changed, and Epic's playtime in seconds. `fresh` skips the
/// playtime cache; `previous` (the exit sync's first result) skips the PUT
/// when the number is the same.
#[allow(clippy::too_many_arguments)]
fn sync_game_blocking(
    api: &HydraApi,
    db: &Db,
    shared: &Shared,
    context: &Context,
    object_id: &str,
    cancel: &Cancel,
    fresh: bool,
    previous: Option<i64>,
) -> Result<(bool, Option<i64>), String> {
    if !sync_current(context) {
        return Ok((false, None));
    }
    let key = keys::game("epic", object_id);
    let scoped = |game: &serde_json::Map<String, Value>| {
        imports::matches_scope(
            game,
            &context.auth.environment,
            &context.auth.user_id,
            Some(&context.connection.connection_id),
        )
    };
    let Some(game) = db.get_in::<serde_json::Map<String, Value>>(keys::GAMES, &key) else {
        return Ok((false, None));
    };
    if game.get("isDeleted").and_then(Value::as_bool) == Some(true)
        || game.get("hasActiveEpicImport").and_then(Value::as_bool) != Some(true)
        || !scoped(&game)
    {
        return Ok((false, None));
    }
    let Some((_, artifact_ids)) = own_game(api, context, object_id)? else {
        return Ok((false, None));
    };
    let current = || sync_current(context);
    let times = shared
        .playtime
        .get(&shared.provider, context, cancel, &current, fresh)
        .map_err(|e| e.code().to_string())?;
    let Some(seconds) = library::game_playtime(&artifact_ids, &times) else {
        return Ok((false, None));
    };
    if !sync_current(context) {
        return Ok((false, Some(seconds)));
    }
    // previous: the exit sync's second pass skips an unchanged number
    if previous != Some(seconds) {
        write_guard("PUT epic game playtime").map_err(|e| e.to_string())?;
        api.put(
            &format!("{EPIC_ENDPOINT}/games/{}", encode(object_id)),
            &json!({
                "connectionId": context.connection.connection_id,
                "artifactIds": artifact_ids,
                "playTimeInSeconds": seconds,
            }),
            hydra_options(),
        )
        .map_err(|e| e.to_string())?;
    }
    let revision = hydra_core::library_actions::hydra_playtime_revision(Some(&key));
    let collection_order_revision = hydra_core::library_actions::collection_order_revision(None);
    let Some((remote, _)) = own_game(api, context, object_id)? else {
        return Ok((false, Some(seconds)));
    };
    let remote = remote.as_object().cloned().unwrap_or_default();
    let mut changed = false;
    let _ = hydra_core::library_actions::update_game_record(db, &key, |latest| {
        if !sync_current(context) || !scoped(latest) {
            return;
        }
        let mut merged = hydra_core::library_sync::merge_imported_profile_game(
            latest,
            &remote,
            Some(collection_order_revision),
        );
        if hydra_core::library_actions::hydra_playtime_revision(Some(&key)) != revision {
            for field in [
                "playTimeInMilliseconds",
                "lastTimePlayed",
                "hasManuallyUpdatedPlaytime",
            ] {
                match latest.get(field) {
                    Some(value) => merged.insert(field.into(), value.clone()),
                    None => merged.remove(field),
                };
            }
        }
        *latest = merged;
        changed = true;
    });
    Ok((changed, Some(seconds)))
}

fn on_sync_finished(finished: Finished) {
    if finished.error.is_some() {
        log::info!(
            "[epic] sync finished: {:?} ({}, {})",
            finished.error,
            finished.origin,
            finished.publication
        );
    }
    crate::pages::settings::integrations::on_epic_sync_finished(&finished);
    crate::ui_thread::invoke(crate::shell::reload_library);
}

/// The card's sync cancel: Ok, or `sync-active` whenever the cancel fails
/// (another connection's run, a failed capture, a failed cancel of the
/// pending run).
pub fn cancel_sync(connection_id: &str, done: impl FnOnce(OperationResult) + 'static) {
    let running = with(|e| {
        e.sync_op.as_ref().map(|op| {
            (
                op.context.connection.connection_id.clone(),
                op.cancel.clone(),
            )
        })
    });
    if let Some((id, cancel)) = running {
        if id != connection_id {
            return done(Err("sync-active".into()));
        }
        cancel.cancel();
        let mut state = sync_state();
        state.status = "cancelling";
        set_sync_state(state);
        return done(Ok(()));
    }
    // A PENDING run with no local operation (left by a previous session).
    let expected = connection_id.to_string();
    capture(move |context| {
        let context = match context {
            Ok(context) if context.connection.connection_id == expected => context,
            _ => return done(Err("sync-active".into())),
        };
        let pending = context
            .connection
            .latest_sync_run
            .as_ref()
            .filter(|r| r.status == "PENDING")
            .map(|r| r.id.clone());
        let user = context.auth.user_id.clone();
        if let (Some(id), Some(api), Some(db), Some(shared)) = (
            pending,
            Some(crate::app::api()),
            Some(crate::app::db()),
            shared(),
        ) {
            let deps = Deps {
                shared,
                api,
                db,
                context,
                subscribed: false,
            };
            // the answer comes back on the UI thread, like the operations'
            let token = uuid::Uuid::new_v4().to_string();
            register_done(&token, done);
            std::thread::spawn(move || {
                use orchestrator::Dependencies;
                let cancelled = deps
                    .cancel_run(&id, &Cancel::new())
                    .and_then(|()| deps.save_journal(None));
                crate::ui_thread::invoke(move |_| {
                    if cancelled.is_err() {
                        return resolve_done(&token, Err("sync-active".into()));
                    }
                    set_sync_state(SyncState::idle(Some(user)));
                    resolve_done(&token, Ok(()));
                });
            });
        } else {
            set_sync_state(SyncState::idle(Some(user)));
            done(Ok(()));
        }
    });
}

/// A removal closure for an Epic download (the folder removal's Epic
/// branch), built on the UI thread (running state, account) and run on a
/// worker. With `keep_update_files`, an update's cancel leaves the installed
/// game alone.
#[allow(clippy::type_complexity)]
pub fn removal_context(
    key: &str,
    keep_update_files: bool,
) -> Option<Box<dyn FnOnce(&Db) -> Result<(), String> + Send>> {
    let db = Some(crate::app::db())?;
    let record = hydra_epic::removal::epic_download(&db, key)?;
    let Some(shared) = shared() else {
        // no integration: an update's cancel still leaves the
        // installed game alone
        if keep_update_files && hydra_epic::removal::is_update(&record) {
            let key = key.to_string();
            return Some(Box::new(move |db: &Db| {
                let downloads = hydra_downloads::layout::all(db);
                hydra_downloads::layout::remove(db, &key, &downloads);
                Ok(())
            }));
        }
        return None;
    };
    let user_data = shared.user_data.clone();
    let context = auth_context();
    // the game runs, or a managed install has a save session
    let running = crate::services::games::is_running_now(key)
        || key.strip_prefix("epic:").is_some_and(|object_id| {
            super::epic_managed::managed().is_some_and(|m| m.saves.has_session(object_id))
        });
    let keeps_files = keep_update_files && hydra_epic::removal::is_update(&record);
    let key = key.to_string();
    Some(Box::new(move |db: &Db| {
        if !running
            && !keeps_files
            && let Some(object_id) = key.strip_prefix("epic:")
            && let Some(managed) = super::epic_managed::managed()
        {
            managed.downloads.stop_dlc_import(object_id);
        }
        hydra_epic::removal::remove_epic_installation(
            db,
            &user_data,
            &key,
            context.as_ref(),
            &|| running,
            keep_update_files,
        )
        .map_err(|e| e.0)?;
        // the download record goes too
        let downloads = hydra_downloads::layout::all(db);
        hydra_downloads::layout::remove(db, &key, &downloads);
        Ok(())
    }))
}

/// Used by the dev hooks: Legendary's availability line for logs.
pub fn describe() -> String {
    let state = state();
    format!(
        "legendary={:?} managed={:?} connected={} session={:?} confirmed={} operation={:?} sync={} window={} page={:?}",
        legendary::availability(),
        legendary::managed_installation_support(),
        state.as_ref().and_then(|s| s.connected()).is_some(),
        state.as_ref().map(|s| s.session_state),
        state.as_ref().is_some_and(|s| s.confirmed),
        state.as_ref().and_then(PublicState::operation_status),
        sync_state().status,
        window::is_open(),
        window::current_page(),
    )
}

/// The game folder's removal with its Epic branch: built on the UI thread,
/// run on a worker. Epic installs lose the managed folder and Legendary's
/// record; anything else is the plain folder removal.
pub fn removal(
    key: &str,
    delete_archive: bool,
) -> impl FnOnce(&Db) -> Result<(), String> + Send + 'static {
    removal_with(key, delete_archive, false)
}

/// [`removal`], and with `keep_epic_update_files` a cancelled Epic update
/// leaves the installed game alone.
pub fn removal_with(
    key: &str,
    delete_archive: bool,
    keep_epic_update_files: bool,
) -> impl FnOnce(&Db) -> Result<(), String> + Send + use<> {
    let epic = removal_context(key, keep_epic_update_files);
    let key = key.to_string();
    move |db: &Db| match epic {
        Some(remove) => remove(db),
        None => hydra_downloads::removal::delete_game_folder(db, &key, delete_archive),
    }
}

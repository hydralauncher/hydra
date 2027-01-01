//! Runs one call of a hoster script in its own QuickJS engine, on a thread
//! that may block. Requests, waits and the browser page run on the downloads
//! runtime; the engine's thread sleeps until one of them ends.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::Utc;
use rquickjs::promise::PromiseState;
use rquickjs::{Context, Ctx, Exception, Function, Module, Object, Promise, Runtime, Value};
use serde::{Deserialize, Serialize};
use serde_json::{Map, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::net::Network;
use super::{Failure, Manifest, Unlocked, list};
use crate::errors::{DlError, DlResult};
use crate::hosters::fuckingfast;
use crate::user_agent;

const PRELUDE: &str = include_str!("prelude.js");
const BRIDGE: &str = include_str!("bridge.js");
/// Not a method of a script: gives its manifest. Functions drop out of the
/// JSON, and a regular expression in `matches` is `{ regex }`.
const READ_MANIFEST: &str = "<manifest>";
/// A script may leave this method out.
const CHECK: &str = "check";
const MEMORY_LIMIT: usize = 64 * 1024 * 1024;
const STACK_LIMIT: usize = 512 * 1024;
/// How long the engine may compute each time it gets control.
const CPU_LIMIT: Duration = Duration::from_secs(1);
const LONGEST_ISOLATED_MS: f64 = 5_000.0;
/// How long a call may take, waits included.
const CALL_LIMIT: Duration = Duration::from_secs(180);
const MOST_AT_ONCE: usize = 32;
const MOST_STORED_BYTES: usize = 1024 * 1024;
const LARGEST_RANGE: u64 = 1024 * 1024 * 1024;
const LONGEST_LOG: usize = 1000;

/// What a call of a script needs.
pub struct Call {
    pub manifest: Manifest,
    pub source: String,
    pub settings: Map<String, serde_json::Value>,
    /// Where the script's storage is kept; nowhere when it only gets read
    pub storage: Option<Arc<StorageFile>>,
    /// Held until the script has stopped and saved its storage
    pub turn: Option<tokio::sync::OwnedMutexGuard<()>>,
    pub network: Network,
}

/// What a script's promise gives, through [`call_script`].
#[derive(Deserialize)]
struct Outcome {
    value: Option<serde_json::Value>,
    error: Option<ScriptError>,
}

#[derive(Deserialize)]
struct ScriptError {
    code: Option<String>,
    message: String,
}

/// The end of a piece of work: its number and what it gave.
type Ended = (u64, DlResult<Option<String>>);

pub async fn unlock(call: Call, url: &str) -> Result<Unlocked, Failure> {
    let network = call.network.clone();
    let more = call.manifest.download_hosts.clone();
    let uses_page = call.manifest.may_use_page();

    // One hidden page serves every script.
    let _page = match uses_page {
        true => Some(fuckingfast::queue().lock().await),
        false => None,
    };
    let result = run(call, "unlock", json!(url)).await;
    if uses_page && let Some(browser) = fuckingfast::browser() {
        match &result {
            // A failed page may hold a stale challenge; start fresh next time.
            Err(_) => browser.close(),
            Ok(_) => browser.close_when_idle(fuckingfast::WINDOW_IDLE_CLOSE),
        }
    }

    let unlocked: Unlocked = serde_json::from_value(result?)
        .map_err(|error| Failure::new(format!("Not an unlocked link: {error}")))?;
    if unlocked
        .range_size
        .is_some_and(|size| !(1..=LARGEST_RANGE).contains(&size))
    {
        return Err(Failure::new("rangeSize is out of range"));
    }
    network
        .check_link(&unlocked.url, &more)
        .await
        .map_err(|error| Failure::new(error.message()))?;
    Ok(unlocked)
}

/// What the script's `check` says about each link: `online`, `offline` or
/// `unknown`. Nothing from a script without that method.
pub async fn check(call: Call, urls: &[String]) -> Result<Vec<String>, Failure> {
    let answer = run(call, CHECK, json!(urls)).await?;
    let states: Option<Vec<String>> = serde_json::from_value(answer)
        .map_err(|error| Failure::new(format!("Not a list of states: {error}")))?;
    let states = states.unwrap_or_default();
    if !states.is_empty() && states.len() != urls.len() {
        return Err(Failure::new("Not one state for each link"));
    }
    Ok(states)
}

/// What a script says about itself, as JSON.
pub async fn manifest(source: String) -> Result<serde_json::Value, Failure> {
    let nothing = json!({
        "id": "new", "version": "", "apiVersion": 0, "hosts": [], "file": "", "sha256": "",
    });
    let call = Call {
        manifest: serde_json::from_value(nothing).expect("an empty manifest"),
        source,
        settings: Map::new(),
        storage: None,
        turn: None,
        network: Network::new(&[]).map_err(|error| Failure::new(error.message()))?,
    };
    run(call, READ_MANIFEST, serde_json::Value::Null).await
}

/// Calls `method` of the script with `argument`.
pub(super) async fn run(
    call: Call,
    method: &'static str,
    argument: serde_json::Value,
) -> Result<serde_json::Value, Failure> {
    // Dropping this future, as when a download is cancelled, stops the script.
    let stop = CancellationToken::new();
    let _stop = stop.clone().drop_guard();
    let handle = tokio::runtime::Handle::current();
    let running =
        tokio::task::spawn_blocking(move || Engine::new(call, handle, stop).run(method, &argument));
    match tokio::time::timeout(CALL_LIMIT, running).await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => Err(Failure::new(error.to_string())),
        Err(_) => Err(Failure::new("The script took too long")),
    }
}

/// The time the engine must give control back by, or earlier when the call
/// stops.
#[derive(Clone)]
struct Deadline(Arc<Mutex<Instant>>, CancellationToken);

impl Deadline {
    fn new(limit: Duration, stop: CancellationToken) -> Deadline {
        Deadline(Arc::new(Mutex::new(Instant::now() + limit)), stop)
    }

    fn at(&self) -> Instant {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, at: Instant) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = at;
    }

    fn passed(&self) -> bool {
        Instant::now() > self.at() || self.1.is_cancelled()
    }
}

fn new_runtime(deadline: &Deadline) -> rquickjs::Result<Runtime> {
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    runtime.set_max_stack_size(STACK_LIMIT);
    let deadline = deadline.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || deadline.passed())));
    Ok(runtime)
}

struct Engine {
    call: Call,
    tokio: tokio::runtime::Handle,
    stop: CancellationToken,
    deadline: Deadline,
    storage: Arc<Mutex<Storage>>,
    /// The last request that got no answer
    network_error: Option<DlError>,
}

impl Engine {
    fn new(call: Call, tokio: tokio::runtime::Handle, stop: CancellationToken) -> Engine {
        Engine {
            storage: Arc::new(Mutex::new(Storage::open(call.storage.clone()))),
            call,
            tokio,
            deadline: Deadline::new(CPU_LIMIT, stop.clone()),
            stop,
            network_error: None,
        }
    }

    fn run(
        mut self,
        method: &str,
        argument: &serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        let broken = |error: rquickjs::Error| Failure::new(error.to_string());
        let runtime = new_runtime(&self.deadline).map_err(broken)?;
        let context = Context::full(&runtime).map_err(broken)?;
        let result = context.with(|ctx| self.call_script(&ctx, method, argument));
        self.storage
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .save();
        let outcome = result?;
        match outcome.error {
            None => Ok(outcome.value.unwrap_or_default()),
            Some(error) => Err(Failure {
                code: error.code,
                message: error.message,
                network: self.network_error,
            }),
        }
    }

    fn call_script(
        &mut self,
        ctx: &Ctx<'_>,
        method: &str,
        argument: &serde_json::Value,
    ) -> Result<Outcome, Failure> {
        let failed = |error: rquickjs::Error| Failure::new(describe(ctx, &error));
        let (ended, mut ends) = mpsc::unbounded_channel();
        let running = Arc::new(AtomicU64::new(0));

        self.enter();
        let host = self.host(ctx, ended, running.clone()).map_err(failed)?;
        let bridge: Function = ctx.eval(BRIDGE).map_err(failed)?;
        let settle: Function = bridge.call((host,)).map_err(failed)?;
        ctx.eval::<(), _>(PRELUDE).map_err(failed)?;

        self.enter();
        let name = format!("{}.js", self.call.manifest.id);
        let (module, loaded) = Module::declare(ctx.clone(), name, self.call.source.as_str())
            .and_then(|module| module.eval())
            .map_err(failed)?;
        self.wait(ctx, &loaded, &settle, &mut ends, &running)?;
        loaded.finish::<()>().map_err(failed)?;
        let script: Value = module.get("default").map_err(failed)?;
        ctx.globals().set("__hoster", script).map_err(failed)?;

        self.enter();
        let promise = match method {
            READ_MANIFEST => "(async () => {
                if (typeof __hoster?.unlock !== 'function') throw new Error('No unlock method');
                return __hoster;
            })()"
                .to_string(),
            CHECK => format!(
                "(async () => typeof __hoster.check === 'function'
                    ? __hoster.check({argument}, __ctx)
                    : null)()"
            ),
            _ => format!("__hoster.{method}({argument}, __ctx)"),
        };
        let answer: Promise = ctx
            .eval(format!(
                "{promise}.then(
                    (value) => JSON.stringify({{ value }}),
                    (error) => JSON.stringify({{ error: {{
                        code: typeof error?.code === 'string' ? error.code : null,
                        message: String(error?.message ?? error),
                    }} }}),
                )"
            ))
            .map_err(failed)?;
        self.wait(ctx, &answer, &settle, &mut ends, &running)?;
        let text = answer.finish::<String>().map_err(failed)?;
        serde_json::from_str(&text).map_err(|error| Failure::new(error.to_string()))
    }

    /// Gives the engine its time to compute.
    fn enter(&self) {
        self.deadline.set(Instant::now() + CPU_LIMIT);
    }

    /// Runs the engine until `promise` settles.
    fn wait<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        promise: &Promise<'js>,
        settle: &Function<'js>,
        ends: &mut mpsc::UnboundedReceiver<Ended>,
        running: &AtomicU64,
    ) -> Result<(), Failure> {
        loop {
            while !self.deadline.passed() && ctx.execute_pending_job() {}
            if self.deadline.passed() {
                return Err(Failure::new("The script computed for too long"));
            }
            if promise.state() != PromiseState::Pending {
                return Ok(());
            }
            if running.load(Ordering::SeqCst) == 0 {
                return Err(Failure::new("The script waits for nothing"));
            }
            let stop = self.stop.clone();
            let (id, result) = self
                .tokio
                .block_on(async {
                    tokio::select! {
                        _ = stop.cancelled() => None,
                        ended = ends.recv() => ended,
                    }
                })
                .ok_or_else(|| Failure::new("The script was stopped"))?;
            running.fetch_sub(1, Ordering::SeqCst);
            let (value, error) = match result {
                Ok(value) => (value, None),
                Err(error) => {
                    let message = error.message();
                    if matches!(error, DlError::Network { .. }) {
                        self.network_error = Some(error);
                    }
                    (None, Some(message))
                }
            };
            self.enter();
            settle
                .call::<_, ()>((id, value, error))
                .map_err(|error| Failure::new(describe(ctx, &error)))?;
        }
    }

    /// The functions prelude.js and bridge.js build on.
    fn host<'js>(
        &self,
        ctx: &Ctx<'js>,
        ended: mpsc::UnboundedSender<Ended>,
        running: Arc<AtomicU64>,
    ) -> rquickjs::Result<Object<'js>> {
        let host = Object::new(ctx.clone())?;
        let id = self.call.manifest.id.clone();
        let info = json!({ "settings": self.call.settings, "userAgent": user_agent::browser() })
            .to_string();
        host.set("info", Function::new(ctx.clone(), move || info.clone())?)?;
        host.set(
            "log",
            Function::new(ctx.clone(), move |level: String, message: String| {
                let message: String = message.chars().take(LONGEST_LOG).collect();
                match level.as_str() {
                    "warn" => log::warn!("[Hosters] {id}: {message}"),
                    _ => log::info!("[Hosters] {id}: {message}"),
                }
            })?,
        )?;
        host.set(
            "sha256",
            Function::new(ctx.clone(), |text: String| list::hash(text.as_bytes()))?,
        )?;
        host.set(
            "base64Decode",
            Function::new(ctx.clone(), |ctx: Ctx<'js>, text: String| {
                decode_base64(&text).ok_or_else(|| throw(&ctx, "Invalid base64"))
            })?,
        )?;
        host.set("parseUrl", Function::new(ctx.clone(), parse_url)?)?;

        let storage = self.storage.clone();
        host.set(
            "storageGet",
            Function::new(ctx.clone(), move |key: String| {
                storage
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&key)
            })?,
        )?;
        let storage = self.storage.clone();
        host.set(
            "storageSet",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, key: String, value: String, ttl_seconds: f64| {
                    let stored = storage.lock().unwrap_or_else(PoisonError::into_inner).set(
                        key,
                        value,
                        ttl_seconds,
                    );
                    stored.ok_or_else(|| throw(&ctx, "The storage is full"))
                },
            )?,
        )?;

        let deadline = self.deadline.clone();
        host.set(
            "runIsolated",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, code: String, timeout_ms: f64| {
                    let limit = timeout_ms.clamp(0.0, LONGEST_ISOLATED_MS);
                    let limit = Duration::from_secs_f64(limit / 1000.0);
                    let (start, until) = (Instant::now(), deadline.at());
                    let result = run_isolated(&code, Deadline::new(limit, deadline.1.clone()));
                    deadline.set(until + start.elapsed());
                    result.map_err(|message| throw(&ctx, &message))
                },
            )?,
        )?;

        let work = Work {
            network: self.call.network.clone(),
            may_use_page: self.call.manifest.may_use_page(),
        };
        let (tokio, stop) = (self.tokio.clone(), self.stop.clone());
        let next = AtomicU64::new(0);
        host.set(
            "start",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, name: String, argument: String| {
                    if running.load(Ordering::SeqCst) >= MOST_AT_ONCE as u64 {
                        return Err(throw(&ctx, "Too many requests at once"));
                    }
                    running.fetch_add(1, Ordering::SeqCst);
                    let id = next.fetch_add(1, Ordering::SeqCst);
                    let (work, ended, stop) = (work.clone(), ended.clone(), stop.clone());
                    tokio.spawn(async move {
                        tokio::select! {
                            // A call that ended must not touch the shared page.
                            biased;
                            _ = stop.cancelled() => {}
                            result = work.run(&name, argument) => {
                                let _ = ended.send((id, result));
                            }
                        }
                    });
                    Ok(id as f64)
                },
            )?,
        )?;
        Ok(host)
    }
}

/// What a script can wait for.
#[derive(Clone)]
struct Work {
    network: Network,
    may_use_page: bool,
}

impl Work {
    async fn run(&self, name: &str, argument: String) -> DlResult<Option<String>> {
        match name {
            "sleep" => {
                let ms = argument.parse::<f64>().unwrap_or(0.0);
                let ms = ms.clamp(0.0, CALL_LIMIT.as_millis() as f64);
                tokio::time::sleep(Duration::from_millis(ms as u64)).await;
                Ok(None)
            }
            "request" => self.network.request(&argument).await.map(Some),
            "pageLoad" => {
                let browser = self.browser()?;
                self.network.check(&argument)?;
                // A page that is still loading may already have what the script needs.
                if let Ok(loaded) =
                    tokio::time::timeout(fuckingfast::PAGE_TIMEOUT, browser.load(argument)).await
                {
                    loaded
                        .map_err(|_| DlError::msg("The page was closed"))?
                        .map_err(DlError::msg)?;
                }
                Ok(None)
            }
            "pageEval" => {
                let answer =
                    tokio::time::timeout(fuckingfast::PAGE_TIMEOUT, self.browser()?.eval(argument))
                        .await
                        .map_err(|_| DlError::msg("The page did not answer"))?
                        .map_err(|_| DlError::msg("The page was closed"))?
                        .map_err(DlError::msg)?;
                // A script without a result gives an empty text.
                Ok(serde_json::from_str::<serde_json::Value>(&answer)
                    .is_ok()
                    .then_some(answer))
            }
            _ => Err(DlError::msg(format!("Unknown function {name}"))),
        }
    }

    fn browser(&self) -> DlResult<Arc<dyn fuckingfast::Browser>> {
        if !self.may_use_page {
            return Err(DlError::msg("No page permission"));
        }
        fuckingfast::browser().ok_or_else(|| DlError::msg("No browser page"))
    }
}

fn throw(ctx: &Ctx<'_>, message: &str) -> rquickjs::Error {
    Exception::throw_message(ctx, message)
}

fn describe(ctx: &Ctx<'_>, error: &rquickjs::Error) -> String {
    if !error.is_exception() {
        return error.to_string();
    }
    let thrown = ctx.catch();
    thrown
        .as_exception()
        .and_then(|exception| exception.message())
        .unwrap_or_else(|| "The script failed".into())
}

fn decode_base64(text: &str) -> Option<String> {
    let clean: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '=')
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    let bytes = data_encoding::BASE64_NOPAD.decode(clean.as_bytes()).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The parts of a URL as JSON, named as in the browser.
fn parse_url(url: String, base: String) -> Option<String> {
    let parsed = match base.is_empty() {
        true => reqwest::Url::parse(&url),
        false => reqwest::Url::parse(&base).and_then(|base| base.join(&url)),
    }
    .ok()?;
    let with = |mark: char, part: Option<&str>| {
        part.filter(|part| !part.is_empty())
            .map(|part| format!("{mark}{part}"))
            .unwrap_or_default()
    };
    let port = parsed
        .port()
        .map(|port| port.to_string())
        .unwrap_or_default();
    let hostname = parsed.host_str().unwrap_or_default();
    Some(
        json!({
            "href": parsed.as_str(),
            "origin": parsed.origin().ascii_serialization(),
            "protocol": format!("{}:", parsed.scheme()),
            "host": format!("{hostname}{}", with(':', Some(&port))),
            "hostname": hostname,
            "port": port,
            "pathname": parsed.path(),
            "search": with('?', parsed.query()),
            "hash": with('#', parsed.fragment()),
        })
        .to_string(),
    )
}

/// Runs a site's own code in a new engine with nothing of ours in it. The
/// result is JSON.
fn run_isolated(code: &str, deadline: Deadline) -> Result<Option<String>, String> {
    let runtime = new_runtime(&deadline).map_err(|error| error.to_string())?;
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    context.with(|ctx| {
        let mut options = rquickjs::context::EvalOptions::default();
        // Site code may use variables it never declares.
        options.strict = false;
        ctx.eval_with_options::<Value, _>(code, options)
            .and_then(|value| ctx.json_stringify(value))
            .and_then(|text| text.map(|text| text.to_string()).transpose())
            .map_err(|error| describe(&ctx, &error))
    })
}

#[derive(Serialize, Deserialize)]
struct Stored {
    /// JSON
    value: String,
    /// Milliseconds since 1970
    expires: Option<i64>,
}

impl Stored {
    fn is_current(&self) -> bool {
        self.expires
            .is_none_or(|at| at > Utc::now().timestamp_millis())
    }
}

/// The file with a script's storage, until the script is removed.
pub struct StorageFile {
    path: PathBuf,
    removed: Mutex<bool>,
}

impl StorageFile {
    pub fn new(path: PathBuf) -> StorageFile {
        StorageFile {
            path,
            removed: Mutex::new(false),
        }
    }

    fn read(&self) -> Option<Vec<u8>> {
        let removed = self.removed.lock().unwrap_or_else(PoisonError::into_inner);
        match *removed {
            true => None,
            false => std::fs::read(&self.path).ok(),
        }
    }

    fn write(&self, content: &[u8]) -> DlResult<()> {
        let removed = self.removed.lock().unwrap_or_else(PoisonError::into_inner);
        match *removed {
            true => Ok(()),
            false => list::write(&self.path, content),
        }
    }

    /// Deletes the file. A call that still runs can't bring it back.
    pub fn remove(&self) {
        let mut removed = self.removed.lock().unwrap_or_else(PoisonError::into_inner);
        *removed = true;
        let _ = std::fs::remove_file(&self.path);
    }
}

/// What a script keeps between runs.
struct Storage {
    file: Option<Arc<StorageFile>>,
    entries: BTreeMap<String, Stored>,
    changed: bool,
}

impl Storage {
    fn open(file: Option<Arc<StorageFile>>) -> Storage {
        let mut entries: BTreeMap<String, Stored> = file
            .as_ref()
            .and_then(|file| file.read())
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        entries.retain(|_, stored| stored.is_current());
        Storage {
            file,
            entries,
            changed: false,
        }
    }

    fn get(&self, key: &str) -> Option<String> {
        let stored = self.entries.get(key).filter(|stored| stored.is_current());
        stored.map(|stored| stored.value.clone())
    }

    /// `None` when there is no room for it.
    fn set(&mut self, key: String, value: String, ttl_seconds: f64) -> Option<()> {
        self.entries.retain(|_, stored| stored.is_current());
        let others: usize = self
            .entries
            .iter()
            .filter(|(name, _)| **name != key)
            .map(|(name, stored)| name.len() + stored.value.len())
            .sum();
        if others + key.len() + value.len() > MOST_STORED_BYTES {
            return None;
        }
        let expires = (ttl_seconds > 0.0)
            .then(|| Utc::now().timestamp_millis() + (ttl_seconds * 1000.0) as i64);
        self.entries.insert(key, Stored { value, expires });
        self.changed = true;
        Some(())
    }

    fn save(&self) {
        let Some(file) = self.file.as_ref().filter(|_| self.changed) else {
            return;
        };
        let text = serde_json::to_vec(&self.entries).unwrap_or_default();
        if let Err(error) = file.write(&text) {
            log::warn!("[Hosters] Could not save a script's storage: {error}");
        }
    }
}

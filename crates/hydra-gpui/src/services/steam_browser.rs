//! A hidden page in the `persist:steam` profile (the one the OpenID sign-in
//! used) that loads one Steam page, runs one script, reads the cookies it
//! needs and closes. The Web API token comes from the store page's
//! `application_config`; the Community session read loads the Community
//! page, which renews steamLoginSecure, before the cookies are copied.
//!
//! [`read_page`] is called from the sync's worker thread and blocks it; the
//! webview itself lives on a thread of its own on Windows
//! (steam_page_thread.rs) and on the UI thread on macOS (webview_host.rs). On
//! Linux it lives in a child process instead (steam_page_helper.rs): WebKitGTK
//! aborted the whole app there.

#[cfg(target_os = "macos")]
use std::cell::RefCell;
#[cfg(not(target_os = "linux"))]
use std::sync::mpsc;
#[cfg(not(target_os = "linux"))]
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use gpui::App;
use serde_json::Value;

#[cfg(windows)]
use super::steam_page_thread::{Request, Session};
#[cfg(target_os = "macos")]
use super::webview_host::{self, Host, Spec};
#[cfg(target_os = "macos")]
use crate::ui_thread;

/// How long one page may take to load and answer.
#[cfg(not(target_os = "linux"))]
const PAGE_TIMEOUT: Duration = Duration::from_secs(60);

/// The Steam pages' user agent: a desktop Chrome.
pub const STEAM_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// The `persist:steam` profile folder (cookies survive restarts, so the
/// sync can reuse the Steam session the sign-in left).
pub fn profile_dir() -> Option<std::path::PathBuf> {
    hydra_db::paths::native_user_data().map(|d| d.join("Partitions").join("steam"))
}

/// What one hidden page gave back.
#[derive(Debug, Default)]
pub struct PageRead {
    /// The page loaded; false when it failed or timed out.
    pub loaded: bool,
    /// The page's URL after the load
    pub url: String,
    /// The script's result
    pub value: Value,
    /// (url asked for, name, value) of the cookies the profile has
    pub cookies: Vec<(String, String, String)>,
}

#[cfg(target_os = "macos")]
struct Open {
    id: u64,
    host: Option<Host>,
    script: String,
    cookie_urls: Vec<String>,
    reply: Option<mpsc::Sender<PageRead>>,
    started: bool,
    reusable: bool,
}

#[cfg(target_os = "macos")]
thread_local! {
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
    static NEXT_ID: RefCell<u64> = const { RefCell::new(0) };
}

/// Loads `url` in a hidden page, runs `script`, reads `cookie_urls`.
/// Blocks the calling (worker) thread; `aborted` closes the page early.
pub fn read_page(
    url: &str,
    script: &str,
    cookie_urls: &[&str],
    aborted: &dyn Fn() -> bool,
) -> Result<PageRead, String> {
    log_profile("reading", url);
    #[cfg(target_os = "linux")]
    let result = super::steam_page_helper::read(
        url,
        script,
        cookie_urls,
        profile_dir(),
        STEAM_USER_AGENT,
        aborted,
    );
    #[cfg(windows)]
    let result =
        Session::read(request(url, script, cookie_urls, false), aborted).map(|(page, _)| page);
    #[cfg(target_os = "macos")]
    let result = read_in_process(url, script, cookie_urls, false, aborted).map(|(page, _)| page);
    match &result {
        Ok(page) => log_page(url, page, cookie_urls),
        Err(error) => {
            log::warn!(target: "steam-sync", "Steam page read failed {} {error}", short_url(url))
        }
    }
    result
}

#[cfg(windows)]
fn request(url: &str, script: &str, cookie_urls: &[&str], is_reusable: bool) -> Request {
    Request {
        url: url.to_owned(),
        script: script.to_owned(),
        cookie_urls: cookie_urls.iter().map(|url| url.to_string()).collect(),
        profile: profile_dir(),
        is_reusable,
    }
}

pub(crate) fn short_url(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(parsed) => format!("{}{}", parsed.host_str().unwrap_or("?"), parsed.path()),
        Err(_) => "unparsable-url".into(),
    }
}

fn log_profile(what: &str, url: &str) {
    let profile = profile_dir();
    #[cfg(target_os = "linux")]
    let cookie_file = profile
        .as_ref()
        .and_then(|dir| std::fs::metadata(dir.join("cookies")).ok())
        .map_or("missing".to_string(), |meta| {
            format!("{} bytes", meta.len())
        });
    #[cfg(not(target_os = "linux"))]
    let cookie_file = "n/a".to_string();
    log::info!(
        target: "steam-sync",
        "Steam page {what} {} profile {} cookie file {cookie_file}",
        short_url(url),
        profile.as_ref().map_or("none".into(), |dir| dir.display().to_string()),
    );
}

fn log_page(asked: &str, page: &PageRead, cookie_urls: &[&str]) {
    let cookies = cookie_urls
        .iter()
        .map(|url| {
            let of: Vec<_> = page.cookies.iter().filter(|(u, _, _)| u == *url).collect();
            let login = of
                .iter()
                .any(|(_, name, value)| name == "steamLoginSecure" && !value.is_empty());
            format!(
                "{} cookies {} steamLoginSecure {}",
                short_url(url),
                of.len(),
                if login { "yes" } else { "no" }
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    log::info!(
        target: "steam-sync",
        "Steam page read {} loaded {} ended at {} value {} ({cookies})",
        short_url(asked),
        page.loaded,
        short_url(&page.url),
        match &page.value {
            Value::Null => "null",
            Value::String(_) => "text",
            _ => "data",
        },
    );
}

pub struct ReusablePage {
    #[cfg(target_os = "linux")]
    helper: super::steam_page_helper::Session,
    #[cfg(windows)]
    session: Session,
    #[cfg(target_os = "macos")]
    id: u64,
}

impl ReusablePage {
    pub fn open(url: &str, aborted: &dyn Fn() -> bool) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        return super::steam_page_helper::Session::open(
            url,
            profile_dir(),
            STEAM_USER_AGENT,
            aborted,
        )
        .map(|helper| Self { helper });
        #[cfg(windows)]
        {
            let (page, session) = Session::read(request(url, "null", &[], true), aborted)?;
            if !page.loaded {
                return Err("the Steam page did not load".into());
            }
            Ok(Self { session })
        }
        #[cfg(target_os = "macos")]
        {
            let (page, id) = read_in_process(url, "null", &[], true, aborted)?;
            if !page.loaded {
                return Err("the Steam page did not load".into());
            }
            Ok(Self { id })
        }
    }

    pub fn evaluate(&mut self, script: &str, aborted: &dyn Fn() -> bool) -> Result<Value, String> {
        #[cfg(target_os = "linux")]
        return self.helper.evaluate(script, aborted);
        #[cfg(windows)]
        return self.session.evaluate(script, aborted);
        #[cfg(target_os = "macos")]
        {
            let (tx, rx) = mpsc::channel();
            let id = self.id;
            let script = script.to_owned();
            ui_thread::invoke(move |_| {
                let send = tx.clone();
                let result = with_open(id, |page| {
                    page.host.as_ref().map(|host| {
                        host.webview
                            .evaluate_script_with_callback(&script, move |text| {
                                let value =
                                    serde_json::from_str(&text).map_err(|error| error.to_string());
                                let _ = send.send(value);
                            })
                    })
                })
                .flatten();
                if !matches!(result, Some(Ok(()))) {
                    let _ = tx.send(Err("the Steam page could not run the request".into()));
                }
            });
            wait_for_reply(&rx, aborted)?
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for ReusablePage {
    fn drop(&mut self) {
        let id = self.id;
        ui_thread::invoke(move |cx| close(id, cx));
    }
}

#[cfg(target_os = "macos")]
fn read_in_process(
    url: &str,
    script: &str,
    cookie_urls: &[&str],
    reusable: bool,
    aborted: &dyn Fn() -> bool,
) -> Result<(PageRead, u64), String> {
    let (tx, rx) = mpsc::channel();
    let (url, script) = (url.to_string(), script.to_string());
    let cookie_urls: Vec<String> = cookie_urls.iter().map(|u| u.to_string()).collect();
    let id = std::sync::Arc::new(std::sync::Mutex::new((None, false)));
    let opened = id.clone();
    ui_thread::invoke(move |cx| {
        let page = open(url, script, cookie_urls, tx, reusable, cx);
        let mut state = opened.lock().unwrap_or_else(|e| e.into_inner());
        if state.1 {
            close(page, cx);
        } else {
            state.0 = Some(page);
        }
    });
    let result = wait_for_reply(&rx, aborted);
    let mut state = id.lock().unwrap_or_else(|e| e.into_inner());
    if result.is_err() {
        state.1 = true;
        if let Some(page) = state.0.take() {
            ui_thread::invoke(move |cx| close(page, cx));
        }
    }
    result.and_then(|page| {
        state
            .0
            .map(|id| (page, id))
            .ok_or("the Steam page window closed".into())
    })
}

#[cfg(not(target_os = "linux"))]
pub(super) fn wait_for_reply<T>(
    rx: &mpsc::Receiver<T>,
    aborted: &dyn Fn() -> bool,
) -> Result<T, String> {
    let deadline = Instant::now() + PAGE_TIMEOUT;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(read) => return Ok(read),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("the Steam page window closed".into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let timed_out = Instant::now() >= deadline;
        if aborted() || timed_out {
            return Err(if timed_out {
                "the Steam page took too long to load".into()
            } else {
                "steam-sync-aborted".into()
            });
        }
    }
}

#[cfg(target_os = "macos")]
fn open(
    url: String,
    script: String,
    cookie_urls: Vec<String>,
    reply: mpsc::Sender<PageRead>,
    reusable: bool,
    cx: &mut App,
) -> u64 {
    let id = NEXT_ID.with(|n| {
        let mut n = n.borrow_mut();
        *n += 1;
        *n
    });
    OPEN.with(|o| {
        o.borrow_mut().push(Open {
            id,
            host: None,
            script,
            cookie_urls,
            reply: Some(reply),
            started: false,
            reusable,
        })
    });
    let spec = Spec {
        title: "Hydra".into(),
        size: (800.0, 600.0),
        hidden: true,
        overlay: false,
        screen: None,
        surface: "steam_page",
        profile: profile_dir(),
        on_closed: None,
    };
    webview_host::create(
        spec,
        Box::new(move |builder| {
            builder
                .with_url(url.as_str())
                .with_user_agent(STEAM_USER_AGENT)
                .with_devtools(false)
                .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
                .with_on_page_load_handler(move |event, _url| {
                    if matches!(event, wry::PageLoadEvent::Finished) {
                        ui_thread::invoke(move |_| on_loaded(id));
                    }
                })
        }),
        cx,
        move |result, cx| match result {
            Ok(host) => {
                let mut host = Some(host);
                with_open(id, |p| p.host = host.take());
                // the read was abandoned while the page opened
                if let Some(host) = host {
                    host.close(cx);
                }
            }
            Err(error) => {
                log::error!(target: "steam-sync", "Steam webview: {error}");
                finish(id, false, cx);
            }
        },
    );
    id
}

#[cfg(target_os = "macos")]
fn with_open<R>(id: u64, f: impl FnOnce(&mut Open) -> R) -> Option<R> {
    OPEN.with(|o| o.borrow_mut().iter_mut().find(|p| p.id == id).map(f))
}

/// The page loaded: run the script, then read the URL and cookies.
#[cfg(target_os = "macos")]
fn on_loaded(id: u64) {
    let script = with_open(id, |p| {
        if p.started || p.host.is_none() {
            return None;
        }
        p.started = true;
        Some(p.script.clone())
    })
    .flatten();
    let Some(script) = script else { return };
    let evaluated = with_open(id, |p| {
        p.host.as_ref().map(|host| {
            host.webview
                .evaluate_script_with_callback(&script, move |json: String| {
                    ui_thread::invoke(move |cx| read_and_close(id, &json, cx));
                })
        })
    })
    .flatten();
    if !matches!(evaluated, Some(Ok(()))) {
        ui_thread::invoke(move |cx| finish(id, false, cx));
    }
}

#[cfg(target_os = "macos")]
fn cookies(host: &Host, urls: &[String]) -> Vec<(String, String, String)> {
    let mut cookies = Vec::new();
    for url in urls {
        match host.webview.cookies_for_url(url) {
            Ok(list) => cookies.extend(
                list.iter()
                    .map(|c| (url.clone(), c.name().to_string(), c.value().to_string())),
            ),
            Err(error) => log::error!(target: "steam-sync", "cookies for {url}: {error}"),
        }
    }
    cookies
}

#[cfg(target_os = "macos")]
fn read_and_close(id: u64, json: &str, cx: &mut App) {
    let read = with_open(id, |p| {
        let host = p.host.as_ref()?;
        Some(PageRead {
            loaded: true,
            url: host.webview.url().unwrap_or_default(),
            value: serde_json::from_str(json).unwrap_or(Value::Null),
            cookies: cookies(host, &p.cookie_urls),
        })
    })
    .flatten();
    match read {
        Some(read) => {
            if let Some(reply) = with_open(id, |p| p.reply.take()).flatten() {
                let _ = reply.send(read);
            }
            if !with_open(id, |page| page.reusable).unwrap_or(false) {
                close(id, cx);
            }
        }
        None => finish(id, false, cx),
    }
}

/// The read ends: even a failed page hands over the profile's cookies (the
/// session read uses them after a failed load).
#[cfg(target_os = "macos")]
fn finish(id: u64, loaded: bool, cx: &mut App) {
    let read = with_open(id, |p| {
        let mut read = PageRead {
            loaded,
            ..Default::default()
        };
        if let Some(host) = p.host.as_ref() {
            read.url = host.webview.url().unwrap_or_default();
            read.cookies = cookies(host, &p.cookie_urls);
        }
        (p.reply.take(), read)
    });
    if let Some((Some(reply), read)) = read {
        let _ = reply.send(read);
    }
    close(id, cx);
}

/// Close the page.
#[cfg(target_os = "macos")]
fn close(id: u64, cx: &mut App) {
    let open = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        o.iter().position(|p| p.id == id).map(|i| o.remove(i))
    });
    if let Some(host) = open.and_then(|o| o.host) {
        host.close(cx);
    }
}

#[cfg(target_os = "linux")]
pub fn accept_cross_site_cookies(webview: &wry::WebView) {
    use webkit2gtk::{CookieAcceptPolicy, CookieManagerExt, WebViewExt, WebsiteDataManagerExt};
    use wry::WebViewExtUnix;
    match webview
        .webview()
        .website_data_manager()
        .and_then(|manager| manager.cookie_manager())
    {
        Some(cookies) => cookies.set_accept_policy(CookieAcceptPolicy::Always),
        None => {
            log::warn!(target: "steam-sync", "Steam cookie policy not set: no cookie manager")
        }
    }
}

#[cfg(target_os = "linux")]
pub fn persist_session_cookies(webview: &wry::WebView) {
    use wry::cookie::time::{Duration, OffsetDateTime};
    const SESSION_COOKIE_LIFETIME: Duration = Duration::days(30);
    let cookies = match webview.cookies() {
        Ok(cookies) => cookies,
        Err(error) => {
            log::warn!(target: "steam-sync", "Steam session cookies could not be read to be kept {error}");
            return;
        }
    };
    let expires = OffsetDateTime::now_utc() + SESSION_COOKIE_LIFETIME;
    let (mut kept, mut failed) = (0, 0);
    for mut cookie in cookies {
        if cookie.expires_datetime().is_some() || cookie.max_age().is_some() {
            continue;
        }
        cookie.set_expires(expires);
        match webview.set_cookie(&cookie) {
            Ok(()) => kept += 1,
            Err(_) => failed += 1,
        }
    }
    log::info!(target: "steam-sync", "Steam session cookies kept on disk {kept}, failed {failed}");
}

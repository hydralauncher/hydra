//! The hidden Steam reads on Linux (steam_browser.rs's `read_page`), in a
//! child process of their own: the app runs itself with `--steam-page-helper`,
//! hands it the page over stdin and reads the result from stdout.
//!
//! WebKitGTK in the app's own process brought the whole app down on a KDE
//! Plasma (Wayland) session: every Steam-imported game page and every
//! startup Steam sync opens a hidden page, and about 0.4s later GTK aborted
//! inside its event pump (`g_log` -> abort, SIGABRT) or the process ended
//! without a word (GDK's `_exit(1)` on a display error). The cause sits in GTK / WebKit on that
//! system and doesn't happen under Xvfb or Weston. In a child process
//! such a failure ends only that read: the sync reports the page as not
//! loaded, the app stays, and the child's GTK / WebKit messages land in the
//! app's log.
//!
//! One read at a time (the pages share the `persist:steam` profile).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::steam_browser::PageRead;

/// The argument that makes the program the helper.
const ARG: &str = "--steam-page-helper";
/// How long the page may take (steam_browser's PAGE_TIMEOUT).
const PAGE_TIMEOUT: Duration = Duration::from_secs(60);
/// The helper's own limit, in case the app is gone.
const HELPER_TIMEOUT: Duration = Duration::from_secs(75);
/// What the log keeps of a failed helper's stderr.
const STDERR_LINES: usize = 20;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub struct Session {
    child: Option<Child>,
    input: Option<ChildStdin>,
    replies: mpsc::Receiver<Value>,
}

impl Session {
    pub fn open(
        url: &str,
        profile: Option<PathBuf>,
        user_agent: &str,
        aborted: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        match Self::open_attempt(url, profile.clone(), user_agent, false, aborted) {
            Err(error) if error.starts_with("the Steam page helper") => {
                log::warn!(target: "steam-sync", "Retrying the Steam page helper without GPU rendering ({error})");
                Self::open_attempt(url, profile, user_agent, true, aborted)
            }
            result => result,
        }
    }

    fn open_attempt(
        url: &str,
        profile: Option<PathBuf>,
        user_agent: &str,
        fallback: bool,
        aborted: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut command = hydra_core::process::command(
            std::env::current_exe().map_err(|error| error.to_string())?,
        );
        configure(command.arg(ARG), fallback);
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        let input = child.stdin.take();
        let output = child.stdout.take().expect("piped Steam helper output");
        let (tx, replies) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Ok(reply) = serde_json::from_str(&line) {
                    if tx.send(reply).is_err() {
                        break;
                    }
                }
            }
        });
        let mut session = Self {
            child: Some(child),
            input,
            replies,
        };
        let reply = session.send(
            json!({
                "url": url,
                "script": "null",
                "profile": profile,
                "userAgent": user_agent,
                "reusable": true,
            }),
            aborted,
        )?;
        if !page_read(&reply).loaded {
            return Err("the Steam page did not load".into());
        }
        Ok(session)
    }

    pub fn evaluate(&mut self, script: &str, aborted: &dyn Fn() -> bool) -> Result<Value, String> {
        let reply = self.send(json!(script), aborted)?;
        let page = page_read(&reply);
        if !page.loaded {
            return Err("the Steam page could not run the request".into());
        }
        Ok(page.value)
    }

    fn send(&mut self, request: Value, aborted: &dyn Fn() -> bool) -> Result<Value, String> {
        let _turn = ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if aborted() {
            return Err("steam-sync-aborted".into());
        }
        let input = self.input.as_mut().ok_or("the Steam page helper closed")?;
        writeln!(input, "{request}").map_err(|error| error.to_string())?;
        let deadline = Instant::now() + PAGE_TIMEOUT;
        loop {
            match self.replies.recv_timeout(Duration::from_millis(100)) {
                Ok(reply) => return Ok(reply),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("the Steam page helper closed".into());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if aborted() || Instant::now() >= deadline {
                if let Some(child) = &mut self.child {
                    let _ = child.kill();
                }
                return Err(if aborted() {
                    "steam-sync-aborted"
                } else {
                    "the Steam page took too long to respond"
                }
                .into());
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.input.take());
        if let Some(mut child) = self.child.take() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

/// Loads `url` in the helper, runs `script`, reads `cookie_urls` (blocks the
/// calling worker thread; `aborted` stops the helper early).
pub fn read(
    url: &str,
    script: &str,
    cookie_urls: &[&str],
    profile: Option<PathBuf>,
    user_agent: &str,
    aborted: &dyn Fn() -> bool,
) -> Result<PageRead, String> {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    match read_attempt(
        url,
        script,
        cookie_urls,
        profile.clone(),
        user_agent,
        false,
        aborted,
    ) {
        Err(error) if error == "the Steam page helper stopped" => {
            log::warn!(target: "steam-sync", "Retrying the Steam page helper without GPU rendering");
            read_attempt(url, script, cookie_urls, profile, user_agent, true, aborted)
        }
        result => result,
    }
}

fn configure(command: &mut Command, fallback: bool) -> &mut Command {
    command
        .env("WEBKIT_DISABLE_DMABUF_RENDERER", "1")
        .env("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    if fallback {
        command
            .env("LIBGL_ALWAYS_SOFTWARE", "1")
            .env("GSK_RENDERER", "cairo");
        if std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()) {
            command.env("GDK_BACKEND", "x11");
        }
    }
    command
}

fn read_attempt(
    url: &str,
    script: &str,
    cookie_urls: &[&str],
    profile: Option<PathBuf>,
    user_agent: &str,
    fallback: bool,
    aborted: &dyn Fn() -> bool,
) -> Result<PageRead, String> {
    let exe = std::env::current_exe().map_err(|e| format!("the Steam page helper: {e}"))?;
    let request = json!({
        "url": url,
        "script": script,
        "cookieUrls": cookie_urls,
        "profile": profile,
        "userAgent": user_agent,
    });
    let mut command = hydra_core::process::command(exe);
    configure(command.arg(ARG), fallback);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("the Steam page helper didn't start: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(request.to_string().as_bytes());
    }
    // both pipes drained on their own threads, so neither fills up
    let stdout = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = out.read_to_string(&mut text);
            text
        })
    });
    let stderr = child.stderr.take().map(|mut err| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = err.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    });
    let deadline = Instant::now() + PAGE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => return Err(format!("the Steam page helper: {error}")),
        }
        let timed_out = Instant::now() >= deadline;
        if aborted() || timed_out {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if timed_out {
                "the Steam page took too long to load".into()
            } else {
                "steam-sync-aborted".into()
            });
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stdout = stdout.and_then(|t| t.join().ok()).unwrap_or_default();
    let stderr = stderr.and_then(|t| t.join().ok()).unwrap_or_default();
    let reply = stdout
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<Value>(line).ok());
    match reply {
        Some(reply) if status.success() => {
            let read = page_read(&reply);
            if !stderr.trim().is_empty() {
                log::info!(target: "steam-sync", "The Steam page helper said{}", stderr_tail(&stderr));
            }
            log::info!(
                target: "steam-sync",
                "Steam page read in the helper: {url} (loaded: {})",
                read.loaded
            );
            Ok(read)
        }
        _ => {
            log::error!(
                target: "steam-sync",
                "The Steam page helper stopped ({}){}",
                describe(status),
                stderr_tail(&stderr)
            );
            Err("the Steam page helper stopped".into())
        }
    }
}

fn page_read(reply: &Value) -> PageRead {
    let text = |key: &str| {
        reply
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    PageRead {
        loaded: reply.get("loaded").and_then(Value::as_bool) == Some(true),
        url: text("url"),
        value: reply.get("value").cloned().unwrap_or(Value::Null),
        cookies: reply
            .get("cookies")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|c| {
                        let field = |i: usize| c.get(i).and_then(Value::as_str).map(str::to_string);
                        Some((field(0)?, field(1)?, field(2)?))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// "exit code 1" / "signal 6 (SIGABRT)"
fn describe(status: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => format!("exit code {code}"),
        (None, Some(signal)) => format!(
            "signal {signal}{}",
            match signal {
                libc::SIGABRT => " (SIGABRT)",
                libc::SIGSEGV => " (SIGSEGV)",
                libc::SIGBUS => " (SIGBUS)",
                libc::SIGILL => " (SIGILL)",
                libc::SIGTRAP => " (SIGTRAP)",
                libc::SIGKILL => " (SIGKILL)",
                _ => "",
            }
        ),
        _ => "unknown status".into(),
    }
}

/// The last lines the helper printed (GLib, GTK and WebKit messages).
fn stderr_tail(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return String::new();
    }
    let start = lines.len().saturating_sub(STDERR_LINES);
    let tail: Vec<String> = lines[start..]
        .iter()
        .map(|l| l.chars().take(300).collect())
        .collect();
    format!(":\n    {}", tail.join("\n    "))
}

// ---- the helper process ------------------------------------------------------

/// At the top of `main`: when started as the helper, run the read and exit
/// (no window, no single-instance lock, no database, no log files).
pub fn run_if_requested() {
    if std::env::args().nth(1).as_deref() != Some(ARG) {
        return;
    }
    let code = helper();
    std::process::exit(code);
}

fn helper() -> i32 {
    use gtk::prelude::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use wry::WebViewBuilderExtUnix;

    let mut input = String::new();
    if std::io::stdin().read_line(&mut input).is_err() {
        return 2;
    }
    let Ok(request) = serde_json::from_str::<Value>(&input) else {
        eprintln!("steam page helper: unreadable request");
        return 2;
    };
    let text = |key: &str| {
        request
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let (url, script, user_agent) = (text("url"), text("script"), text("userAgent"));
    let cookie_urls: Vec<String> = request
        .get("cookieUrls")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let profile = request
        .get("profile")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    // HYDRA_DEV_STEAM_PAGE_HELPER=abort|exit: a helper that dies the two
    // ways GTK did on that KDE Plasma session
    match std::env::var("HYDRA_DEV_STEAM_PAGE_HELPER").as_deref() {
        Ok("abort") => {
            eprintln!("steam page helper: aborting (HYDRA_DEV_STEAM_PAGE_HELPER)");
            std::process::abort();
        }
        Ok("exit") => {
            eprintln!("steam page helper: exiting (HYDRA_DEV_STEAM_PAGE_HELPER)");
            return 1;
        }
        _ => {}
    }

    gtk::glib::set_prgname(Some("hydralauncher"));
    if let Err(error) = gtk::init() {
        eprintln!("steam page helper: GTK failed to start: {error}");
        return 2;
    }
    let window = gtk::OffscreenWindow::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_size_request(800, 600);
    window.add(&content);
    window.show_all();
    let finished = Arc::new(AtomicBool::new(false));
    let on_finished = finished.clone();
    let mut context = wry::WebContext::new(profile);
    let built = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url.as_str())
        .with_user_agent(user_agent.as_str())
        .with_devtools(false)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_on_page_load_handler(move |event, _url| {
            if matches!(event, wry::PageLoadEvent::Finished) {
                on_finished.store(true, Ordering::SeqCst);
            }
        })
        .build_gtk(&content);
    let webview = match built {
        Ok(webview) => webview,
        Err(error) => {
            eprintln!("steam page helper: the webview didn't open: {error}");
            return 2;
        }
    };
    super::steam_browser::accept_cross_site_cookies(&webview);
    content.show_all();

    let result: Arc<Mutex<Option<String>>> = Arc::default();
    let deadline = Instant::now() + HELPER_TIMEOUT;
    let mut started = false;
    let reply = loop {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        if Instant::now() >= deadline {
            return 3;
        }
        // the page loaded: run the script once
        if !started && finished.load(Ordering::SeqCst) {
            started = true;
            let slot = result.clone();
            let evaluated = webview.evaluate_script_with_callback(&script, move |json: String| {
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(json);
            });
            if evaluated.is_err() {
                // a failed page still hands over the profile's cookies
                break reply_of(&webview, &cookie_urls, false, Value::Null);
            }
        }
        if let Some(json) = result.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let value = serde_json::from_str(&json).unwrap_or(Value::Null);
            break reply_of(&webview, &cookie_urls, true, value);
        }
        std::thread::sleep(Duration::from_millis(8));
    };
    println!("{reply}");
    let _ = std::io::stdout().flush();
    super::steam_browser::persist_session_cookies(&webview);
    if request.get("reusable").and_then(Value::as_bool) == Some(true)
        && reply.get("loaded").and_then(Value::as_bool) == Some(true)
    {
        serve_requests(&webview);
    }
    super::steam_browser::persist_session_cookies(&webview);
    // window.destroy(), and a moment for the profile's cookie store
    drop(webview);
    // SAFETY: the window is ours and nothing else holds it.
    unsafe { window.destroy() };
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    0
}

fn serve_requests(webview: &wry::WebView) {
    let (send, requests) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let Ok(script) = serde_json::from_str::<String>(&line) else {
                break;
            };
            if send.send(script).is_err() {
                break;
            }
        }
    });
    loop {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        let script = match requests.recv_timeout(Duration::from_millis(8)) {
            Ok(script) => script,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let (send, evaluated) = mpsc::channel();
        let queued = webview.evaluate_script_with_callback(&script, move |reply| {
            let _ = send.send(reply);
        });
        let deadline = Instant::now() + HELPER_TIMEOUT;
        let reply = if queued.is_ok() {
            loop {
                while gtk::events_pending() {
                    gtk::main_iteration_do(false);
                }
                match evaluated.recv_timeout(Duration::from_millis(8)) {
                    Ok(reply) => break serde_json::from_str(&reply).ok(),
                    Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
                    Err(_) => break None,
                }
            }
        } else {
            None
        };
        let loaded = reply.is_some();
        println!(
            "{}",
            reply_of(webview, &[], loaded, reply.unwrap_or(Value::Null))
        );
        let _ = std::io::stdout().flush();
        if !loaded {
            break;
        }
    }
}

fn reply_of(webview: &wry::WebView, cookie_urls: &[String], loaded: bool, value: Value) -> Value {
    let mut cookies = Vec::new();
    for url in cookie_urls {
        match webview.cookies_for_url(url) {
            Ok(list) => cookies.extend(list.iter().map(|c| json!([url, c.name(), c.value()]))),
            Err(error) => eprintln!("steam page helper: cookies for {url}: {error}"),
        }
    }
    json!({
        "loaded": loaded,
        "url": webview.url().unwrap_or_default(),
        "value": value,
        "cookies": cookies,
    })
}

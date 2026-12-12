use std::cell::Cell;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::rc::Rc;
use std::sync::{Arc, OnceLock, mpsc};
use std::time::Duration;

use gpui::App;
use gtk::prelude::*;
use hydra_downloads::hosters::fuckingfast::{self, Browser};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{mpsc as async_mpsc, oneshot};
use tokio::time::{Instant, timeout, timeout_at};
use wry::WebViewBuilderExtUnix;

const ARG: &str = "--hoster-page-helper";

static BROWSER: OnceLock<Arc<HelperBrowser>> = OnceLock::new();

type Reply = Result<String, String>;

#[derive(Deserialize, Serialize)]
enum Request {
    Load(String),
    Eval(String),
}

enum Message {
    Load(String, oneshot::Sender<Result<(), String>>),
    Eval(String, oneshot::Sender<Reply>),
    Close,
    CloseWhenIdle(Duration),
}

struct HelperBrowser(async_mpsc::UnboundedSender<Message>);

impl Browser for HelperBrowser {
    fn load(&self, url: String) -> oneshot::Receiver<Result<(), String>> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Message::Load(url, tx));
        rx
    }

    fn eval(&self, script: String) -> oneshot::Receiver<Reply> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Message::Eval(script, tx));
        rx
    }

    fn close(&self) {
        let _ = self.0.send(Message::Close);
    }

    fn close_when_idle(&self, after: Duration) {
        let _ = self.0.send(Message::CloseWhenIdle(after));
    }
}

pub fn init(user_data: &Path) {
    let partition = fuckingfast::PARTITION.trim_start_matches("persist:");
    let profile = user_data.join("Partitions").join(partition);
    let worker = || -> io::Result<Arc<HelperBrowser>> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (tx, rx) = async_mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("hoster-browser".into())
            .spawn(move || runtime.block_on(serve(rx, &profile)))?;
        Ok(Arc::new(HelperBrowser(tx)))
    };
    match worker() {
        Ok(browser) => {
            let _ = BROWSER.set(browser.clone());
            fuckingfast::set_browser(browser);
        }
        Err(error) => {
            log::error!("[FuckingFast] Could not start the hoster browser worker: {error}")
        }
    }
}

async fn serve(mut messages: async_mpsc::UnboundedReceiver<Message>, profile: &Path) {
    let mut helper = None;
    let mut idle = None;
    loop {
        let message = match idle {
            Some(deadline) => match timeout_at(deadline, messages.recv()).await {
                Ok(message) => message,
                Err(_) => Some(Message::Close),
            },
            None => messages.recv().await,
        };
        match message {
            Some(Message::Load(url, mut tx)) => {
                idle = None;
                if let Some(result) =
                    exchange(&mut helper, Request::Load(url), profile, tx.closed()).await
                {
                    let _ = tx.send(result.map(|_| ()));
                }
            }
            Some(Message::Eval(script, mut tx)) => {
                idle = None;
                if let Some(result) =
                    exchange(&mut helper, Request::Eval(script), profile, tx.closed()).await
                {
                    let _ = tx.send(result);
                }
            }
            Some(Message::CloseWhenIdle(after)) => idle = Some(Instant::now() + after),
            Some(Message::Close) => {
                idle = None;
                if let Some(session) = helper.take() {
                    let _ = session.stop().await;
                }
            }
            None => break,
        }
    }
}

async fn exchange(
    helper: &mut Option<Helper>,
    request: Request,
    profile: &Path,
    cancelled: impl Future<Output = ()>,
) -> Option<Reply> {
    if helper.is_none() && matches!(request, Request::Load(_)) {
        match Helper::start(profile) {
            Ok(session) => *helper = Some(session),
            Err(error) => {
                log::error!("[FuckingFast] Could not open the hoster page: {error}");
            }
        }
    }
    let session = helper.as_mut()?;
    let result = tokio::select! {
        result = timeout(fuckingfast::PAGE_TIMEOUT, session.exchange(request)) => {
            result.map_err(io::Error::from).flatten()
        }
        () = cancelled => Err(io::Error::new(io::ErrorKind::Interrupted, "request cancelled")),
    };
    match result {
        Ok(reply) => Some(reply),
        Err(error) => {
            if let Some(session) = helper.take() {
                let status = session
                    .stop()
                    .await
                    .map(|status| status.to_string())
                    .unwrap_or_else(|error| error.to_string());
                log::warn!("[FuckingFast] The hoster page helper stopped ({status}): {error}");
            }
            None
        }
    }
}

struct Helper {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Helper {
    fn start(profile: &Path) -> io::Result<Self> {
        let mut child = Command::from(hydra_core::process::command(std::env::current_exe()?))
            .arg(ARG)
            .arg(profile)
            .env("WEBKIT_DISABLE_DMABUF_RENDERER", "1")
            .env("WEBKIT_DISABLE_COMPOSITING_MODE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let input = child.stdin.take().expect("piped stdin");
        let output = BufReader::new(child.stdout.take().expect("piped stdout"));
        let mut stderr = BufReader::new(child.stderr.take().expect("piped stderr")).lines();
        tokio::spawn(async move {
            while let Ok(Some(line)) = stderr.next_line().await {
                log::warn!("[FuckingFast webview] {line}");
            }
        });
        Ok(Self {
            child,
            input,
            output,
        })
    }

    async fn exchange(&mut self, request: Request) -> io::Result<Reply> {
        let mut line = serde_json::to_vec(&request)?;
        line.push(b'\n');
        self.input.write_all(&line).await?;
        let mut reply = String::new();
        if self.output.read_line(&mut reply).await? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(serde_json::from_str(&reply)?)
    }

    async fn stop(mut self) -> io::Result<ExitStatus> {
        drop(self.input);
        match timeout(Duration::from_secs(1), self.child.wait()).await {
            Ok(status) => status,
            Err(_) => {
                self.child.kill().await?;
                self.child.wait().await
            }
        }
    }
}

pub fn run_if_requested() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(ARG)) {
        return;
    }
    let profile = args.next().map(PathBuf::from);
    match run_helper(profile) {
        Ok(()) => std::process::exit(0),
        Err(error) => {
            eprintln!("Hoster page helper: {error}");
            std::process::exit(1);
        }
    }
}

fn run_helper(profile: Option<PathBuf>) -> anyhow::Result<()> {
    gtk::glib::set_prgname(Some("hydralauncher"));
    gtk::init()?;
    let window = gtk::OffscreenWindow::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_size_request(800, 600);
    window.add(&content);
    window.show_all();

    let finished = Rc::new(Cell::new(false));
    let on_finished = finished.clone();
    let mut context = wry::WebContext::new(profile);
    let webview = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_url("about:blank")
        .with_devtools(false)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, wry::PageLoadEvent::Finished) && url != "about:blank" {
                on_finished.set(true);
            }
        })
        .build_gtk(&content)
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    content.show_all();

    let (tx, requests) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(request) = serde_json::from_str::<Request>(&line) else {
                break;
            };
            if tx.send(request).is_err() {
                break;
            }
        }
    });

    let mut loading = false;
    loop {
        super::auth_gtk::pump();
        if loading && finished.replace(false) {
            loading = false;
            reply(Ok(String::new()))?;
        }
        match requests.try_recv() {
            Ok(Request::Load(url)) => {
                finished.set(false);
                match webview.load_url(&url) {
                    Ok(()) => loading = true,
                    Err(error) => reply(Err(error.to_string()))?,
                }
            }
            Ok(Request::Eval(script)) => {
                if let Err(error) = webview.evaluate_script_with_callback(&script, |value| {
                    let _ = reply(Ok(value));
                }) {
                    reply(Err(error.to_string()))?;
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(8)),
        }
    }

    drop(webview);
    unsafe { window.destroy() };
    let deadline = std::time::Instant::now() + Duration::from_millis(300);
    while std::time::Instant::now() < deadline {
        super::auth_gtk::pump();
        std::thread::sleep(Duration::from_millis(8));
    }
    Ok(())
}

fn reply(result: Reply) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &result)?;
    stdout.write_all(b"\n")?;
    stdout.flush()
}

pub fn dev_probe(url: String, cx: &mut App) {
    let Some(browser) = BROWSER.get() else {
        return;
    };
    cx.spawn(async move |_| {
        let loaded = browser.load(url).await;
        eprintln!("[hoster-browser] probe: load {loaded:?}");
        if matches!(loaded, Ok(Ok(()))) {
            eprintln!(
                "[hoster-browser] probe: title {:?}",
                browser.eval("document.title".into()).await
            );
        }
        browser.close();
    })
    .detach();
}

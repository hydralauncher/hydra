use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use serde_json::Value;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::CoUninitialize;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostThreadMessageW, QS_ALLINPUT,
    TranslateMessage, WM_NULL, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use super::steam_browser::{PageRead, STEAM_USER_AGENT, wait_for_reply};
use super::webview_runtime;

const SURFACE: &str = "steam_page";
const SIZE: (i32, i32) = (800, 600);
const OFF_SCREEN: i32 = -32000;
const WAKE_INTERVAL_MS: u32 = 100;
const NOT_RUN: &str = "the Steam page could not run the request";

pub struct Request {
    pub url: String,
    pub script: String,
    pub cookie_urls: Vec<String>,
    pub profile: Option<PathBuf>,
    pub is_reusable: bool,
}

struct Evaluation {
    script: String,
    reply: mpsc::Sender<Result<Value, String>>,
}

pub struct Session {
    evaluations: mpsc::Sender<Evaluation>,
    thread: Arc<Mutex<Option<u32>>>,
}

impl Session {
    pub fn read(request: Request, aborted: &dyn Fn() -> bool) -> Result<(PageRead, Self), String> {
        let (evaluations, asked) = mpsc::channel();
        let (reply, read) = mpsc::channel();
        let thread = Arc::new(Mutex::new(None));
        let session = Self {
            evaluations,
            thread: thread.clone(),
        };
        std::thread::Builder::new()
            .name("steam-page".into())
            .spawn(move || {
                set(&thread, Some(unsafe { GetCurrentThreadId() }));
                run(request, &reply, &asked);
                set(&thread, None);
            })
            .map_err(|error| error.to_string())?;
        let page = wait_for_reply(&read, aborted)?;
        Ok((page, session))
    }

    pub fn evaluate(&self, script: &str, aborted: &dyn Fn() -> bool) -> Result<Value, String> {
        let (reply, value) = mpsc::channel();
        let evaluation = Evaluation {
            script: script.to_owned(),
            reply,
        };
        self.evaluations
            .send(evaluation)
            .map_err(|_| "the Steam page window closed")?;
        self.wake();
        wait_for_reply(&value, aborted)?
    }

    fn wake(&self) {
        let thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(id) = *thread {
            unsafe { PostThreadMessageW(id, WM_NULL, 0, 0) };
        }
    }
}

fn set(thread: &Mutex<Option<u32>>, id: Option<u32>) {
    *thread.lock().unwrap_or_else(PoisonError::into_inner) = id;
}

struct HiddenWindow(HWND);

impl HiddenWindow {
    fn open() -> Option<Self> {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                OFF_SCREEN,
                OFF_SCREEN,
                SIZE.0,
                SIZE.1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        (!window.is_null()).then_some(Self(window))
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

impl raw_window_handle::HasWindowHandle for HiddenWindow {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let handle = std::num::NonZeroIsize::new(self.0 as isize)
            .ok_or(raw_window_handle::HandleError::Unavailable)?;
        let raw = raw_window_handle::Win32WindowHandle::new(handle).into();
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw) })
    }
}

fn run(request: Request, reply: &mpsc::Sender<PageRead>, asked: &mpsc::Receiver<Evaluation>) {
    let failed = |error: &str| {
        let _ = webview_runtime::report_failure(SURFACE, error);
        log::error!(target: "steam-sync", "Steam webview: {error}");
        let _ = reply.send(PageRead::default());
    };
    if !webview_runtime::installed() {
        return failed(webview_runtime::MISSING);
    }
    let Some(window) = HiddenWindow::open() else {
        return failed("the window could not be made");
    };
    let mut context = wry::WebContext::new(request.profile.clone());
    let is_loaded = Arc::new(AtomicBool::new(false));
    let loaded = is_loaded.clone();
    let built = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_focused(false)
        .with_bounds(wry::Rect {
            position: wry::dpi::LogicalPosition::new(0, 0).into(),
            size: wry::dpi::LogicalSize::new(SIZE.0, SIZE.1).into(),
        })
        .with_url(request.url.as_str())
        .with_user_agent(STEAM_USER_AGENT)
        .with_devtools(false)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_on_page_load_handler(move |event, _url| {
            if matches!(event, wry::PageLoadEvent::Finished) {
                loaded.store(true, Ordering::SeqCst);
            }
        })
        .build_as_child(&window);
    match built {
        Ok(webview) => serve(&webview, &request, &is_loaded, reply, asked),
        Err(error) => failed(&error.to_string()),
    }
    drop(window);
    drop(context);
    unsafe { CoUninitialize() };
}

fn serve(
    webview: &wry::WebView,
    request: &Request,
    is_loaded: &AtomicBool,
    reply: &mpsc::Sender<PageRead>,
    asked: &mpsc::Receiver<Evaluation>,
) {
    let result: Arc<Mutex<Option<String>>> = Arc::default();
    let mut is_started = false;
    let mut is_answered = false;
    loop {
        pump();
        if !is_started && is_loaded.load(Ordering::SeqCst) {
            is_started = true;
            let slot = result.clone();
            let queued = webview.evaluate_script_with_callback(&request.script, move |json| {
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(json);
            });
            if queued.is_err() {
                let _ = reply.send(page_of(webview, request, false, Value::Null));
                return;
            }
        }
        let json = result.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(json) = json.filter(|_| !is_answered) {
            is_answered = true;
            let value = serde_json::from_str(&json).unwrap_or(Value::Null);
            let is_sent = reply.send(page_of(webview, request, true, value)).is_ok();
            if !is_sent || !request.is_reusable {
                return;
            }
        }
        loop {
            match asked.try_recv() {
                Ok(evaluation) => evaluate(webview, evaluation),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
    }
}

fn evaluate(webview: &wry::WebView, evaluation: Evaluation) {
    let Evaluation { script, reply } = evaluation;
    let answer = reply.clone();
    let queued = webview.evaluate_script_with_callback(&script, move |json| {
        let value = serde_json::from_str(&json).map_err(|error| error.to_string());
        let _ = answer.send(value);
    });
    if queued.is_err() {
        let _ = reply.send(Err(NOT_RUN.into()));
    }
}

fn page_of(webview: &wry::WebView, request: &Request, loaded: bool, value: Value) -> PageRead {
    let mut cookies = Vec::new();
    for url in &request.cookie_urls {
        match webview.cookies_for_url(url) {
            Ok(list) => cookies.extend(list.iter().map(|cookie| {
                let (name, value) = (cookie.name().to_string(), cookie.value().to_string());
                (url.clone(), name, value)
            })),
            Err(error) => log::error!(target: "steam-sync", "cookies for {url}: {error}"),
        }
    }
    PageRead {
        loaded,
        url: webview.url().unwrap_or_default(),
        value,
        cookies,
    }
}

fn pump() {
    unsafe {
        MsgWaitForMultipleObjectsEx(
            0,
            std::ptr::null(),
            WAKE_INTERVAL_MS,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        );
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

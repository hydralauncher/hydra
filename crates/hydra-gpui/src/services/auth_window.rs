//! The auth site in an OS webview (WebView2 on Windows, WKWebView on macOS)
//! as the child of a small GPUI window, and the sign-in from the
//! `hydralauncher://auth` redirect it ends with. The account pages end with
//! `hydralauncher://update-account`, the two-factor pages with
//! `hydralauncher://two-factor`.
//!
//! Linux: WebKitGTK in its own GTK window (auth_gtk.rs).

#[cfg(not(target_os = "linux"))]
use std::cell::Cell;
use std::cell::RefCell;
#[cfg(not(target_os = "linux"))]
use std::rc::Rc;
#[cfg(not(target_os = "linux"))]
use std::time::Duration;

use base64::Engine;
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};
use hydra_db::keys;
use serde_json::{Value, json};

use crate::app::{self, tr};
use crate::components::toast;
use crate::theme::{self, hex};
use crate::ui_thread;

/// The auth site's page to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    SignIn,
    UpdateEmail,
    UpdatePassword,
    TwoFactor,
    TwoFactorSetup,
}

impl Page {
    fn path(self) -> &'static str {
        match self {
            Page::SignIn => "/",
            Page::UpdateEmail => "/update-email",
            Page::UpdatePassword => "/update-password",
            Page::TwoFactor => "/two-factor",
            Page::TwoFactorSetup => "/two-factor/setup",
        }
    }
}

#[cfg(not(target_os = "linux"))]
const REVEAL_TIMEOUT: Duration = Duration::from_secs(3);

#[cfg(windows)]
const HIDE_NATIVE_PASSWORD_REVEAL: &str = "(() => {
  const add = () => {
    const style = document.createElement('style');
    style.textContent = 'input::-ms-reveal { display: none; }';
    (document.head || document.documentElement).appendChild(style);
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', add);
  } else {
    add();
  }
})();";

struct Open {
    window: AnyWindowHandle,
    #[cfg(not(target_os = "linux"))]
    _webview: Option<wry::WebView>,
    #[cfg(not(target_os = "linux"))]
    _context: Option<wry::WebContext>,
    #[cfg(not(target_os = "linux"))]
    shown: bool,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

/// The window behind the webview: #1c1c1c until the webview is attached,
/// then transparent so it shows through.
struct AuthView {
    attached: bool,
}

impl Render for AuthView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // once attached nothing is painted: GPUI's composition layer sits
        // above child windows (a topmost DirectComposition target), so the
        // webview shows only through a transparent frame
        div()
            .size_full()
            .text_color(hex(theme::BODY))
            .bg(if self.attached {
                theme::black(0.0)
            } else {
                hex(0x1c1c1c)
            })
    }
}

/// Opens the auth window on `page`: `lng`, plus a fresh token for the
/// account pages.
pub fn open(page: Page, cx: &mut App) {
    #[cfg(target_os = "linux")]
    if super::auth_gtk::is_open() {
        super::auth_gtk::present();
        return;
    }
    #[cfg(not(target_os = "linux"))]
    {
        let open_window = OPEN.with(|o| o.borrow().as_ref().map(|open| (open.window, open.shown)));
        if let Some((window, shown)) = open_window {
            if shown {
                let _ = window.update(cx, |_, window, _| window.activate());
            }
            return;
        }
    }
    let language = app::i18n().language().to_string();
    let base = hydra_core::config::auth_url();
    if page != Page::SignIn {
        // The token refresh runs off the UI thread, then the window opens.
        let api = app::api();
        ui_thread::spawn(
            "auth-token",
            move || api.fresh_access_token().unwrap_or_default(),
            move |token, cx| show(&base, page, &language, Some(&token), cx),
        );
    } else {
        show(&base, page, &language, None, cx);
    }
}

fn show(base: &str, page: Page, language: &str, token: Option<&str>, cx: &mut App) {
    let mut url =
        match reqwest::Url::parse(&format!("{}{}", base.trim_end_matches('/'), page.path())) {
            Ok(url) => url,
            Err(error) => {
                log::error!("auth url: {error}");
                return;
            }
        };
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("lng", language);
        if let Some(token) = token {
            query.append_pair("token", token);
        }
    }
    show_window(url.to_string(), cx);
}

/// Linux: a GTK window around WebKitGTK.
#[cfg(target_os = "linux")]
fn show_window(url: String, cx: &mut App) {
    super::auth_gtk::open(&url, on_navigation, cx);
}

/// Windows: once the WebView2 runtime is there (webview_runtime.rs
/// installs it when it's missing; it shows what went wrong if it can't).
#[cfg(windows)]
fn show_window(url: String, cx: &mut App) {
    super::webview_runtime::when_ready(Some("auth"), true, cx, move |ready, cx| {
        if ready {
            open_window(url, cx);
        }
    });
}

#[cfg(target_os = "macos")]
fn show_window(url: String, cx: &mut App) {
    open_window(url, cx);
}

/// A 600x640 window, not resizable, the webview filling it.
#[cfg(not(target_os = "linux"))]
fn open_window(url: String, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(600.), px(640.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Hydra".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        is_resizable: false,
        is_minimizable: false,
        show: false,
        focus: false,
        #[cfg(windows)]
        windows_window_background: gpui::WindowsWindowBackground::Transparent,
        ..Default::default()
    };
    let close_target = Rc::new(Cell::new(None));
    let should_close_target = close_target.clone();
    let result = crate::services::taskbar_identity::open_window(cx, options, move |window, cx| {
        window.on_window_should_close(cx, move |window, cx| {
            window.set_visible(false);
            if let Some(any) = should_close_target.get()
                && let Some(open) = take_open_if(any)
            {
                drop(open);
                focus_main(cx);
            }
            true
        });
        super::analytics::watch(window, "window.sign_in", cx);
        cx.new(|_| AuthView { attached: false })
    });
    let handle = match result {
        Ok(handle) => handle,
        Err(error) => {
            log::error!("auth window: {error}");
            show_open_failed(None, cx);
            return;
        }
    };
    let typed = handle;
    let any: AnyWindowHandle = handle.into();
    close_target.set(Some(any));
    OPEN.with(|o| {
        *o.borrow_mut() = Some(Open {
            window: any,
            _webview: None,
            _context: None,
            shown: false,
        })
    });
    // WebView2's creation pumps window messages while it waits: done with
    // the App borrowed, GPUI's window procedure would re-enter it. A task
    // builds it from the window's raw handle with nothing borrowed.
    let raw = any.update(cx, |_, window, _| {
        use raw_window_handle::HasWindowHandle;
        window.window_handle().map(|h| h.as_raw()).ok()
    });
    let Ok(Some(raw)) = raw else {
        log::error!("auth window: no native handle");
        if take_open_if(any).is_some() {
            let _ = any.update(cx, |_, window, _| window.remove_window());
        }
        show_open_failed(None, cx);
        return;
    };
    cx.spawn(async move |cx| {
        let parent = Parent(raw);
        let mut context =
            wry::WebContext::new(hydra_db::paths::native_user_data().map(|d| d.join("WebView2")));
        let builder = wry::WebViewBuilder::new_with_web_context(&mut context)
            .with_url(url.as_str())
            .with_background_color((0x1c, 0x1c, 0x1c, 0xff))
            .with_general_autofill_enabled(false);
        #[cfg(windows)]
        let builder = builder.with_initialization_script(HIDE_NATIVE_PASSWORD_REVEAL);
        let built = builder
            .with_bounds(wry::Rect {
                position: wry::dpi::LogicalPosition::new(0.0, 0.0).into(),
                size: wry::dpi::LogicalSize::new(600.0, 640.0).into(),
            })
            .with_navigation_handler(move |url| on_navigation_for(url, Some(any)))
            .with_new_window_req_handler(on_new_window)
            .with_on_page_load_handler(move |event, _| {
                if matches!(event, wry::PageLoadEvent::Finished) {
                    ui_thread::invoke(move |cx| reveal_if(cx, any));
                }
            })
            .build_as_child(&parent);
        let _ = cx.update(|cx| match built {
            Ok(webview) => {
                log::info!(target: "auth", "auth webview ready");
                let stored = OPEN.with(|o| {
                    let mut open = o.borrow_mut();
                    if let Some(open) = open.as_mut().filter(|open| open.window == any) {
                        open._webview = Some(webview);
                        open._context = Some(context);
                        true
                    } else {
                        false
                    }
                });
                if stored {
                    let _ = typed.update(cx, |view, _, cx| {
                        view.attached = true;
                        cx.notify();
                    });
                }
            }
            Err(error) => {
                log::error!("auth webview: {error}");
                #[cfg(windows)]
                let code = super::webview_runtime::report_failure("sign_in", &error.to_string());
                #[cfg(not(windows))]
                let code = None;
                if take_open_if(any).is_some() {
                    let _ = any.update(cx, |_, window, _| window.remove_window());
                    show_open_failed(code, cx);
                }
            }
        });
    })
    .detach();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(REVEAL_TIMEOUT).await;
        let _ = cx.update(|cx| reveal_if(cx, any));
    })
    .detach();
}

#[cfg(not(target_os = "linux"))]
fn reveal_if(cx: &mut App, only: AnyWindowHandle) {
    let window = OPEN.with(|o| {
        o.borrow_mut()
            .as_mut()
            .filter(|o| !o.shown && o.window == only)
            .map(|o| {
                o.shown = true;
                o.window
            })
    });
    if let Some(window) = window {
        let _ = window.update(cx, |_, window, _| {
            window.set_visible(true);
            window.activate();
        });
    }
}

#[cfg(windows)]
pub fn remove_old_profile() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(exe_name) = exe.file_name() else {
        return;
    };
    let mut name = exe_name.to_os_string();
    name.push(".WebView2");
    let old = exe.with_file_name(name);
    if !old.is_dir() {
        return;
    }
    match std::fs::remove_dir_all(&old) {
        Ok(()) => log::info!("auth: removed the old WebView2 profile {}", old.display()),
        Err(error) => log::warn!(
            "auth: removing the old WebView2 profile {}: {error}",
            old.display()
        ),
    }
}

/// The window didn't open; `code`: the webview's HRESULT, shown under the
/// title.
#[cfg(not(target_os = "linux"))]
fn show_open_failed(code: Option<u32>, cx: &mut App) {
    let title = tr("app.auth_window_failed");
    let message = code.map(|code| {
        app::tr_with(
            "app.webview_error_code",
            &[("code", format!("0x{code:08X}").into())],
        )
    });
    if crate::big_picture::root().is_some() {
        crate::big_picture::components::toast::show_error(
            title.to_string(),
            hydra_bp_data::toast::ToastOptions {
                message: message.as_ref().map(ToString::to_string),
                ..Default::default()
            },
            cx,
        );
    }
    match message {
        Some(message) => toast::error_with(title, message, ERROR_TOAST_MS, cx),
        None => toast::error(title, cx),
    }
}

/// The failure toast with its error code stays a little longer.
#[cfg(not(target_os = "linux"))]
const ERROR_TOAST_MS: u64 = 6000;

#[cfg(not(target_os = "linux"))]
fn take_open_if(window: AnyWindowHandle) -> Option<Open> {
    OPEN.with(|o| {
        let mut open = o.borrow_mut();
        if open.as_ref().is_some_and(|open| open.window == window) {
            open.take()
        } else {
            None
        }
    })
}

#[cfg(not(target_os = "linux"))]
fn focus_main(cx: &mut App) {
    let main = crate::big_picture::window().or_else(|| crate::shell::main_window(cx));
    if let Some(main) = main {
        cx.defer(move |cx| {
            let _ = main.update(cx, |_, window, _| window.activate());
        });
    }
}

/// A window's raw handle, as the parent wry builds the webview in.
#[cfg(not(target_os = "linux"))]
struct Parent(raw_window_handle::RawWindowHandle);

#[cfg(not(target_os = "linux"))]
impl raw_window_handle::HasWindowHandle for Parent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        // SAFETY: the window outlives the webview (it is removed after the
        // webview is dropped, see `close`)
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(self.0) })
    }
}

/// The `hydralauncher://` redirects end the flow.
fn on_navigation(url: String) -> bool {
    on_navigation_for(url, None)
}

fn on_navigation_for(url: String, window: Option<AnyWindowHandle>) -> bool {
    if url.starts_with("hydralauncher://auth") {
        ui_thread::invoke(move |cx| {
            if close_matching(window, cx) {
                handle_external_auth(&url, cx);
            }
        });
        return false;
    }
    if url.starts_with("hydralauncher://update-account") {
        ui_thread::invoke(move |cx| {
            if !close_matching(window, cx) {
                return;
            }
            // the account section reads the new user
            app::reload_user_then(cx, |cx| {
                crate::components::toast::success(
                    app::tr("settings.account_data_updated_successfully"),
                    cx,
                )
            });
        });
        return false;
    }
    if url.starts_with("hydralauncher://two-factor") {
        ui_thread::invoke(move |cx| {
            if close_matching(window, cx) {
                on_two_factor_changed(cx);
            }
        });
        return false;
    }
    true
}

/// The two-factor pages ended (set up, turned off, or new recovery codes):
/// read the user again, which also updates the recovery codes left, and say
/// which way `twoFactor` went, if it changed.
fn on_two_factor_changed(cx: &mut App) {
    let was_on = two_factor_on(app::user_details());
    app::reload_user_then(cx, move |cx| {
        match (was_on, two_factor_on(app::user_details())) {
            (false, true) => toast::show(
                toast::Kind::Success,
                tr("settings.two_factor_enabled"),
                Some(tr("settings.two_factor_enabled_message")),
                toast::DEFAULT_MS,
                cx,
            ),
            (true, false) => toast::success(tr("settings.two_factor_disabled"), cx),
            _ => {}
        }
    });
}

fn two_factor_on(user: Option<Value>) -> bool {
    user.is_some_and(|user| user.get("twoFactor").is_some_and(|t| !t.is_null()))
}

pub(super) fn on_new_window(url: String, _: wry::NewWindowFeatures) -> wry::NewWindowResponse {
    if url.starts_with("http://") || url.starts_with("https://") {
        super::checkout::open_external(&url);
    }
    wry::NewWindowResponse::Deny
}

pub fn close(cx: &mut App) {
    close_matching(None, cx);
}

fn close_matching(window: Option<AnyWindowHandle>, cx: &mut App) -> bool {
    #[cfg(target_os = "linux")]
    {
        let _ = window;
        super::auth_gtk::close();
        return true;
    }
    #[cfg(not(target_os = "linux"))]
    let open = match window {
        Some(window) => take_open_if(window),
        None => OPEN.with(|o| o.borrow_mut().take()),
    };
    #[cfg(not(target_os = "linux"))]
    if let Some(open) = open {
        let window = open.window;
        let _ = window.update(cx, |_, window, _| window.set_visible(false));
        drop(open);
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        });
        #[cfg(not(target_os = "linux"))]
        focus_main(cx);
        true
    } else {
        false
    }
}

/// Signs in with the redirect's base64 JSON payload.
pub fn handle_external_auth(uri: &str, cx: &mut App) {
    let Ok(url) = reqwest::Url::parse(uri) else {
        return;
    };
    let Some(payload) = url
        .query_pairs()
        .find(|(k, _)| k == "payload")
        .map(|(_, v)| v.into_owned())
    else {
        return;
    };
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload.trim()));
    let Some(data) = decoded
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        log::error!("auth: unreadable payload");
        return;
    };
    let text = |k: &str| {
        data.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let core = app::core();
    // A new account: the previous account's remote ids and visibility no
    // longer apply.
    if let Err(error) = hydra_core::library_sync::clear_games_remote_ids(&core.db) {
        log::error!("auth: clearing remote ids: {error}");
    }
    core.api.sign_in(
        &text("accessToken"),
        &text("refreshToken"),
        data.get("expiresIn").and_then(Value::as_f64).unwrap_or(0.0),
    );
    let jwt = text("workwondersJwt");
    if !jwt.is_empty() {
        let mut stored: Value = core.db.get(keys::AUTH).unwrap_or_else(|| json!({}));
        if let Some(map) = stored.as_object_mut() {
            map.insert("workwondersJwt".into(), json!(jwt));
        }
        let _ = core.db.put(keys::AUTH, &stored);
    }
    // the library sync (the games upload)
    crate::services::library_sync::on_signed_in();
    crate::services::download_sources::on_signed_in();
    // The Steam startup sync runs from library_sync::on_signed_in and the
    // Epic one from app::reload_user (epic::on_auth_maybe_changed).
    hydra_core::souvenir_worker::trigger();
    crate::services::achievements::on_signed_in();
    crate::services::realtime::connect(cx);
    // the event is the user's who signed in, known once they are read
    app::reload_user_then(cx, |_| {
        hydra_analytics::track(hydra_analytics::Event::SignIn);
    });
    crate::shell::reload_library(cx);
    use crate::big_picture::prompts;
    prompts::tell(
        prompts::Message {
            subject: prompts::Subject::SignedIn,
            kind: hydra_bp_data::toast::ToastType::Success,
            title: tr("app.successfully_signed_in"),
            text: None,
            game: None,
        },
        cx,
    );
}

/// Dev hook (`--resign-in`): replay the `hydralauncher://auth` redirect with
/// the session already stored, to exercise sign-in without a password. The
/// tokens never leave the process.
pub fn dev_sign_in_again(cx: &mut App) {
    let core = app::core();
    let Some(stored) = core.db.get::<Value>(keys::AUTH) else {
        log::error!("resign-in: not signed in");
        return;
    };
    let expiration = stored
        .get("tokenExpirationTimestamp")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    // sign_in stores expiresIn minus the 5 minute offset again
    let expires_in = ((expiration - app::now_ms() as f64) / 1000.0 + 300.0).max(0.0);
    let payload = json!({
        "accessToken": stored.get("accessToken").cloned().unwrap_or(Value::Null),
        "refreshToken": stored.get("refreshToken").cloned().unwrap_or(Value::Null),
        "expiresIn": expires_in,
        "workwondersJwt": stored.get("workwondersJwt").cloned().unwrap_or(Value::Null),
    });
    let encoded = base64::engine::general_purpose::STANDARD.encode(payload.to_string());
    let mut url = reqwest::Url::parse("hydralauncher://auth").expect("static url");
    url.query_pairs_mut().append_pair("payload", &encoded);
    handle_external_auth(url.as_str(), cx);
}

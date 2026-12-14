//! Epic's sign-in page in an 800x860 "Epic Games" window with a private,
//! throwaway webview profile (an incognito WebView2/WebKitGTK session,
//! gone afterwards).
//!
//! Only https navigations are allowed. When the main frame lands on Epic's
//! redirect for Legendary's client (`/id/api/redirect?clientId=…&responseType=code`)
//! the window hides and the page body (`{"authorizationCode": …}`) is read
//! once; the code goes to the integration and never reaches the UI. The
//! window is a webview_host.rs host.

use std::cell::RefCell;

use gpui::App;
use hydra_epic::protocol::{
    EPIC_AUTH_RESPONSE_MAX_LENGTH, is_authorization_return, is_https_navigation, login_url,
    parse_authorization_response,
};

use super::webview_host::{self, Host, Spec};
use crate::ui_thread;

const WINDOW_WIDTH: f64 = 800.0;
const WINDOW_HEIGHT: f64 = 860.0;

/// How the sign-in ended.
pub enum Outcome {
    Code(String),
    Cancelled,
    /// "auth-failed" | "invalid-response"
    Failed(&'static str),
}

/// The flow of one operation (closing / completed / reading).
struct Flow {
    operation: String,
    done: bool,
    reading: bool,
}

type Callback = Box<dyn Fn(String, Outcome, &mut App)>;

thread_local! {
    static FLOW: RefCell<Option<Flow>> = const { RefCell::new(None) };
    static OPEN: RefCell<Option<Host>> = const { RefCell::new(None) };
    static CALLBACK: RefCell<Option<std::rc::Rc<Callback>>> = const { RefCell::new(None) };
}

fn active(operation: &str) -> bool {
    FLOW.with(|f| {
        f.borrow()
            .as_ref()
            .is_some_and(|flow| flow.operation == operation && !flow.done)
    })
}

/// Ends the flow once and reports it.
fn finish(operation: &str, outcome: Outcome, cx: &mut App) {
    let fire = FLOW.with(|f| match f.borrow_mut().as_mut() {
        Some(flow) if flow.operation == operation && !flow.done => {
            flow.done = true;
            true
        }
        _ => false,
    });
    if fire && let Some(callback) = CALLBACK.with(|c| c.borrow().clone()) {
        callback(operation.to_string(), outcome, cx);
    }
}

fn with_webview<R>(f: impl FnOnce(&wry::WebView) -> R) -> Option<R> {
    OPEN.with(|o| o.borrow().as_ref().map(|host| f(&host.webview)))
}

/// The return page is read hidden.
fn hide(cx: &mut App) {
    OPEN.with(|o| {
        if let Some(host) = o.borrow().as_ref() {
            host.hide(cx);
        }
    });
}

/// No more callbacks, and the window (with its incognito profile:
/// cookies, storage, auth cache) goes away.
pub fn close(cx: &mut App) {
    FLOW.with(|f| {
        if let Some(flow) = f.borrow_mut().as_mut() {
            flow.done = true;
        }
    });
    if let Some(host) = OPEN.with(|o| o.borrow_mut().take()) {
        host.close(cx);
    }
}

/// Opens the sign-in window; `on_outcome(operation, outcome)` fires once.
pub fn open(
    operation: &str,
    on_outcome: impl Fn(String, Outcome, &mut App) + 'static,
    cx: &mut App,
) {
    close(cx);
    CALLBACK.with(|c| *c.borrow_mut() = Some(std::rc::Rc::new(Box::new(on_outcome))));
    FLOW.with(|f| {
        *f.borrow_mut() = Some(Flow {
            operation: operation.to_string(),
            done: false,
            reading: false,
        })
    });
    let closed_operation = operation.to_string();
    let spec = Spec {
        title: "Epic Games".into(),
        size: (WINDOW_WIDTH, WINDOW_HEIGHT),
        hidden: false,
        overlay: false,
        screen: Some("window.epic_sign_in"),
        surface: "epic_sign_in",
        // a throwaway profile: the builder asks for incognito
        #[cfg(not(target_os = "linux"))]
        profile: hydra_db::paths::native_user_data().map(|d| d.join("WebView2")),
        #[cfg(target_os = "linux")]
        profile: None,
        // the user closed the window: cancelled
        on_closed: Some(Box::new(move |cx| {
            OPEN.with(|o| o.borrow_mut().take());
            finish(&closed_operation, Outcome::Cancelled, cx);
        })),
    };
    let nav_operation = operation.to_string();
    let popup_operation = operation.to_string();
    let load_operation = operation.to_string();
    webview_host::create(
        spec,
        Box::new(move |builder| {
            builder
                .with_url(login_url())
                .with_incognito(true)
                // navigations and redirects: https only; the return hides
                // the window
                .with_navigation_handler(move |url: String| {
                    if !is_https_navigation(&url) {
                        return false;
                    }
                    if is_authorization_return(&url) {
                        let operation = nav_operation.clone();
                        ui_thread::invoke(move |cx| {
                            if active(&operation) {
                                hide(cx);
                            }
                        });
                    }
                    true
                })
                // popups: https only; a popup that is the return itself is
                // loaded (hidden) in the main view.
                .with_new_window_req_handler(move |url: String, _features| {
                    if !is_https_navigation(&url) {
                        return wry::NewWindowResponse::Deny;
                    }
                    if is_authorization_return(&url) {
                        let operation = popup_operation.clone();
                        ui_thread::invoke(move |cx| {
                            if active(&operation) {
                                hide(cx);
                                with_webview(|w| w.load_url(&url));
                            }
                        });
                        return wry::NewWindowResponse::Deny;
                    }
                    popup_response(url)
                })
                // downloads are refused
                .with_download_started_handler(|_, _| false)
                // the window's title follows the page
                .with_document_title_changed_handler(|title: String| {
                    if title.is_empty() {
                        return;
                    }
                    ui_thread::invoke(move |cx| {
                        OPEN.with(|o| {
                            if let Some(host) = o.borrow().as_ref() {
                                host.set_title(&title, cx);
                            }
                        });
                    });
                })
                .with_on_page_load_handler(move |event, url| {
                    if !matches!(event, wry::PageLoadEvent::Finished)
                        || !is_authorization_return(&url)
                    {
                        return;
                    }
                    let operation = load_operation.clone();
                    ui_thread::invoke(move |cx| {
                        if active(&operation) {
                            hide(cx);
                            read_body(operation, url, cx);
                        }
                    });
                })
        }),
        cx,
        {
            let operation = operation.to_string();
            move |result, cx| match result {
                Ok(host) => {
                    if !active(&operation) {
                        // closed or replaced while it opened
                        host.close(cx);
                        return;
                    }
                    let _ = host.webview.focus();
                    OPEN.with(|o| *o.borrow_mut() = Some(host));
                }
                Err(error) => {
                    // the webview couldn't be created
                    log::error!("epic auth webview: {error}");
                    finish(&operation, Outcome::Failed("auth-failed"), cx);
                }
            }
        },
    );
}

/// The return page finished loading: read `document.body.innerText`.
fn read_body(operation: String, url: String, cx: &mut App) {
    let start = FLOW.with(|f| match f.borrow_mut().as_mut() {
        Some(flow) if flow.operation == operation && !flow.done && !flow.reading => {
            flow.reading = true;
            true
        }
        _ => false,
    });
    if !start {
        return;
    }
    let script = format!(
        "(document.body && document.body.innerText || \"\").slice(0, {})",
        EPIC_AUTH_RESPONSE_MAX_LENGTH + 1
    );
    let op = operation.clone();
    let started = with_webview(|webview| {
        webview
            .evaluate_script_with_callback(&script, move |json: String| {
                let body: Option<String> = serde_json::from_str(&json).ok();
                let op = op.clone();
                let expected = url.clone();
                ui_thread::invoke(move |cx| {
                    if !active(&op) {
                        return;
                    }
                    // Only the validated main frame counts.
                    let still = with_webview(|w| w.url().ok())
                        .flatten()
                        .is_some_and(|u| u == expected);
                    let Some(body) = body.filter(|_| still) else {
                        finish(&op, Outcome::Failed("auth-failed"), cx);
                        return;
                    };
                    match parse_authorization_response(&body) {
                        Ok(code) => finish(&op, Outcome::Code(code), cx),
                        Err(_) => finish(&op, Outcome::Failed("invalid-response"), cx),
                    }
                });
            })
            .is_ok()
    })
    .unwrap_or(false);
    if !started {
        finish(&operation, Outcome::Failed("auth-failed"), cx);
    }
}

/// Dev hook: the page the window shows (host and path, never the query).
pub fn current_page() -> Option<String> {
    with_webview(|w| w.url().ok())
        .flatten()
        .and_then(|u| reqwest::Url::parse(&u).ok())
        .and_then(|u| u.host_str().map(|h| format!("{h}{}", u.path())))
}

/// Dev hook: load Epic's redirect for Legendary's client in the open window
/// (signed out, Epic answers without a code: exercises the return handling).
pub fn dev_load_redirect() {
    let mut redirect =
        reqwest::Url::parse("https://www.epicgames.com/id/api/redirect").expect("static");
    redirect
        .query_pairs_mut()
        .append_pair("clientId", hydra_epic::protocol::EPIC_OAUTH_CLIENT_ID)
        .append_pair("responseType", "code");
    with_webview(|w| w.load_url(redirect.as_str()));
}

/// Dev hook: the window is up.
pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

/// [`close`] from code without the App at hand: the flow ends now (no more
/// callbacks), the window goes away on the next UI turn.
pub fn close_soon() {
    FLOW.with(|f| {
        if let Some(flow) = f.borrow_mut().as_mut() {
            flow.done = true;
        }
    });
    ui_thread::invoke(close);
}

/// Dev hook (HYDRA_DEV_EPIC_WINDOW=1): the sign-in window on its own (no
/// Legendary, nothing linked). After 12s it prints the page, then loads
/// Epic's redirect: signed out, Epic answers without a code, so the return
/// handling ends the flow with a failure, printed.
pub fn dev_open(cx: &mut App) {
    open(
        "dev",
        |_, outcome, _| {
            let outcome = match outcome {
                Outcome::Code(_) => "code (not printed)".to_string(),
                Outcome::Cancelled => "cancelled".into(),
                Outcome::Failed(error) => format!("failed {error}"),
            };
            eprintln!("[epic-window] outcome: {outcome}");
        },
        cx,
    );
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(12))
            .await;
        eprintln!(
            "[epic-window] page: {:?} open: {}",
            current_page(),
            is_open()
        );
        dev_load_redirect();
        cx.background_executor()
            .timer(std::time::Duration::from_secs(8))
            .await;
        eprintln!("[epic-window] after redirect: open: {}", is_open());
        let _ = cx.update(close);
    })
    .detach();
}

#[cfg(target_os = "linux")]
fn popup_response(url: String) -> wry::NewWindowResponse {
    ui_thread::invoke(move |_| {
        with_webview(|w| w.load_url(&url));
    });
    wry::NewWindowResponse::Deny
}

#[cfg(not(target_os = "linux"))]
fn popup_response(_url: String) -> wry::NewWindowResponse {
    wry::NewWindowResponse::Allow
}

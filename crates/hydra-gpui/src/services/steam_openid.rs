//! The Steam sign-in page in a 600x800 window with the persistent
//! `persist:steam` profile, ended by the `hydralauncher://steam-connected`
//! redirect (or an `oauth_linked_provider=steam` page, or a JSON error
//! body).

use std::cell::RefCell;

use gpui::App;
use hydra_core::integrations::{
    OpenIdReturn, parse_steam_openid_error_body, parse_steam_openid_return,
};

use super::steam_browser::{STEAM_USER_AGENT, profile_dir};
use super::webview_host::{self, Host, Spec};
use crate::ui_thread;

struct Open {
    host: Option<Host>,
    finished: bool,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

pub fn close(cx: &mut App) {
    if let Some(host) = OPEN.with(|o| o.borrow_mut().take()).and_then(|o| o.host) {
        host.close(cx);
    }
}

/// The flow ended: close the window once, then tell the card.
fn finish(result: OpenIdReturn, url: &str, cx: &mut App) {
    let already = OPEN.with(|o| {
        o.borrow_mut().as_mut().is_none_or(|open| {
            let was = open.finished;
            open.finished = true;
            was
        })
    });
    if already {
        return;
    }
    match &result {
        OpenIdReturn::Success => {
            #[cfg(target_os = "linux")]
            OPEN.with(|o| {
                if let Some(host) = o.borrow().as_ref().and_then(|open| open.host.as_ref()) {
                    super::steam_browser::persist_session_cookies(&host.webview);
                }
            });
            log::info!(target: "steam-sync", "Steam OpenID returned to Hydra {url}")
        }
        OpenIdReturn::Error(code) => {
            log::error!(target: "steam-sync", "Steam OpenID failed {code} {url}")
        }
    }
    close(cx);
    crate::pages::settings::integrations::on_steam_openid_return(result, cx);
}

/// Returns true when the URL ended the flow (and the navigation must stop).
fn intercept(url: &str) -> bool {
    let Some(result) = parse_steam_openid_return(url) else {
        return false;
    };
    let url = url.to_string();
    ui_thread::invoke(move |cx| finish(result, &url, cx));
    true
}

/// An API error page instead of a redirect: its body names the error.
fn read_body(url: String) {
    OPEN.with(|o| {
        let open = o.borrow();
        let Some(host) = open
            .as_ref()
            .filter(|open| !open.finished)
            .and_then(|open| open.host.as_ref())
        else {
            return;
        };
        let _ = host.webview.evaluate_script_with_callback(
            r#"(document.body && document.body.innerText) || """#,
            move |json: String| {
                let text: String = serde_json::from_str(&json).unwrap_or_default();
                if let Some(result) = parse_steam_openid_error_body(&text) {
                    let url = url.clone();
                    ui_thread::invoke(move |cx| finish(result, &url, cx));
                }
            },
        );
    });
}

/// The sign-in window, on `authorization_url`.
pub fn open(authorization_url: &str, cx: &mut App) {
    log::info!("Opening Steam OpenID authorization window");
    close(cx);
    OPEN.with(|o| {
        *o.borrow_mut() = Some(Open {
            host: None,
            finished: false,
        })
    });
    let url = authorization_url.to_string();
    let spec = Spec {
        title: "Hydra".into(),
        size: (600.0, 800.0),
        hidden: false,
        overlay: false,
        screen: Some("window.steam_sign_in"),
        surface: "steam_sign_in",
        profile: profile_dir(),
        // the user closed it: the flow is over
        on_closed: Some(Box::new(|_| {
            OPEN.with(|o| o.borrow_mut().take());
        })),
    };
    webview_host::create(
        spec,
        Box::new(move |builder| {
            builder
                .with_url(url.as_str())
                .with_user_agent(STEAM_USER_AGENT)
                // every navigation and redirect
                .with_navigation_handler(|url: String| !intercept(&url))
                // the return can come through a popup too
                .with_new_window_req_handler(|url: String, _features| {
                    if intercept(&url) {
                        wry::NewWindowResponse::Deny
                    } else {
                        wry::NewWindowResponse::Allow
                    }
                })
                // a finished load: an API error page instead of a redirect
                .with_on_page_load_handler(|event, url| {
                    if matches!(event, wry::PageLoadEvent::Finished) {
                        ui_thread::invoke(move |_| read_body(url));
                    }
                })
        }),
        cx,
        |result, cx| match result {
            Ok(host) => {
                #[cfg(target_os = "linux")]
                super::steam_browser::accept_cross_site_cookies(&host.webview);
                let mut host = Some(host);
                OPEN.with(|o| {
                    if let Some(open) = o.borrow_mut().as_mut() {
                        open.host = host.take();
                    }
                });
                // closed (or finished) while it opened
                if let Some(host) = host {
                    host.close(cx);
                }
            }
            Err(error) => {
                log::error!("steam openid webview: {error}");
                OPEN.with(|o| o.borrow_mut().take());
            }
        },
    );
}

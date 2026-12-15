//! The profile drawn by a web renderer (proof of concept): the React page
//! from web/ (`yarn build:embed`), served by hydra-profile-web on 127.0.0.1
//! with this app's session, in a native web view placed over the page's
//! area. `backend.rs` is the renderer; `HYDRA_WEB_PROFILE=0` keeps the GPUI
//! profile.

mod backend;

use std::cell::RefCell;

use gpui::{
    App, Context, EventEmitter, IntoElement, ParentElement, Render, Styled, Subscription,
    WeakEntity, Window, canvas, div, px,
};
use hydra_profile_web::{ProfileServer, Session};

use crate::nav::NavEvent;
use crate::theme;

pub use backend::LABEL;

thread_local! {
    static SERVER: RefCell<Option<ProfileServer>> = const { RefCell::new(None) };
    static PAGE: RefCell<Option<WeakEntity<WebProfilePage>>> = const { RefCell::new(None) };
}

pub fn enabled() -> bool {
    backend::available() && std::env::var("HYDRA_WEB_PROFILE").map_or(true, |v| v != "0")
}

fn url_for(path: &str) -> Option<String> {
    SERVER.with(|server| {
        let mut server = server.borrow_mut();
        if server.is_none() {
            let api_base = hydra_core::config::api_url();
            let session = Session::from_provider(
                &api_base,
                Box::new(|| crate::app::api().valid_access_token()),
            );
            match ProfileServer::start(hydra_profile_web::dist_dir(), session) {
                Ok(started) => {
                    log::info!("web profile: serving on {}", started.addr);
                    *server = Some(started);
                }
                Err(e) => {
                    log::error!("web profile: {e}");
                    return None;
                }
            }
        }
        let language = crate::app::i18n().language().to_string();
        server
            .as_ref()
            .map(|s| s.url(backend::NAME, path, &language))
    })
}

fn app_path(web_path: &str) -> String {
    let (path, query) = web_path.split_once('?').unwrap_or((web_path, ""));
    let mut parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if parts.first() == Some(&"game") && parts.len() > 3 {
        parts.truncate(3);
    }
    let path = format!("/{}", parts.join("/"));
    if query.is_empty() {
        path
    } else {
        format!("{path}?{query}")
    }
}

/// A JSON message from the page (`ready`, `navigate`).
pub fn on_message(message: &str, cx: &mut App) {
    let Ok(message) = serde_json::from_str::<serde_json::Value>(message) else {
        return;
    };
    match message["type"].as_str() {
        Some("ready") => log::info!("web profile: ready in {}", LABEL),
        Some("navigate") => {
            let Some(path) = message["path"].as_str().map(app_path) else {
                return;
            };
            let page = PAGE.with(|p| p.borrow().as_ref().and_then(WeakEntity::upgrade));
            if let Some(page) = page {
                page.update(cx, |_, cx| cx.emit(NavEvent::Navigate(path)));
            }
        }
        Some("hydra-cloud") => {
            crate::hydra_cloud::show(message["feature"].as_str().unwrap_or_default())
        }
        _ => {}
    }
}

pub struct WebProfilePage {
    path: Option<String>,
    _bounds: Option<Subscription>,
}

impl EventEmitter<NavEvent> for WebProfilePage {}

impl WebProfilePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        PAGE.with(|p| *p.borrow_mut() = Some(weak));
        WebProfilePage {
            path: None,
            _bounds: None,
        }
    }

    /// Shows `/profile/<user>[/<tab>]`; the same path again keeps the page.
    pub fn open(&mut self, pathname: &str, cx: &mut Context<Self>) {
        if self.path.as_deref() != Some(pathname) {
            match url_for(pathname) {
                Some(url) => backend::open(&url, cx),
                None => return,
            }
            self.path = Some(pathname.to_string());
        }
        backend::show(cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut App) {
        backend::hide(cx);
    }
}

impl Render for WebProfilePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self._bounds.is_none() {
            self._bounds = Some(cx.observe_window_bounds(window, |_, _, _| backend::main_moved()));
        }
        div()
            .size_full()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::hex(theme::BACKGROUND))
            .text_size(px(theme::BODY_SIZE))
            .text_color(theme::hex(theme::MUTED))
            .child(format!("Perfil via {LABEL}"))
            .child(
                canvas(
                    |bounds, window, _| {
                        let frame = (
                            f32::from(bounds.origin.x),
                            f32::from(bounds.origin.y),
                            f32::from(bounds.size.width),
                            f32::from(bounds.size.height),
                        );
                        backend::set_frame(frame, window);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
    }
}

#[cfg(target_os = "linux")]
pub fn prefer_x11() {
    let on = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let web_profile = std::env::var_os("HYDRA_WEB_PROFILE").is_none_or(|v| v != "0");
    if web_profile && backend::available() && on("WAYLAND_DISPLAY") && on("DISPLAY") {
        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }
}

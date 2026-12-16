//! The profile drawn by a web renderer (proof of concept): the React page
//! from web/ (`yarn build:embed`), served by hydra-profile-web on 127.0.0.1
//! with this app's session, in a native web view placed over the page's
//! area. `backend.rs` is the renderer; `HYDRA_WEB_PROFILE=0` keeps the GPUI
//! profile.

mod backend;

use std::cell::RefCell;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    KeyUpEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render,
    ScrollWheelEvent, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, canvas,
    div, prelude::FluentBuilder, px,
};
use hydra_profile_web::{ProfileServer, Session};

use crate::nav::NavEvent;
use crate::theme;

pub use backend::LABEL;

thread_local! {
    static SERVER: RefCell<Option<ProfileServer>> = const { RefCell::new(None) };
    static PAGE: RefCell<Option<WeakEntity<WebProfilePage>>> = const { RefCell::new(None) };
}

#[cfg(target_os = "linux")]
pub fn prepare() {
    if enabled() {
        backend::prepare();
    }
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

fn query_value<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

fn app_path(web_path: &str, title: Option<&str>) -> String {
    let (path, query) = web_path.split_once('?').unwrap_or((web_path, ""));
    let mut parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if parts.first() == Some(&"game") && parts.len() > 3 {
        if parts.last() == Some(&"achievements") {
            return crate::nav::achievements_path(
                parts[1],
                parts[2],
                title.unwrap_or_default(),
                query_value(query, "user"),
            );
        }
        parts.truncate(3);
    }
    let path = format!("/{}", parts.join("/"));
    if query.is_empty() {
        path
    } else {
        format!("{path}?{query}")
    }
}

fn game_identity(path: &str) -> Option<(String, String)> {
    let path = path.split('?').next().unwrap_or_default();
    let mut parts = path.trim_start_matches('/').split('/');
    if parts.next() != Some("game") {
        return None;
    }
    let shop = parts.next().filter(|s| !s.is_empty())?;
    let object_id = parts.next().filter(|s| !s.is_empty())?;
    Some((shop.to_string(), object_id.to_string()))
}

fn library_changed(message: &serde_json::Value, cx: &mut App) {
    let (Some(shop), Some(object_id)) = (message["shop"].as_str(), message["objectId"].as_str())
    else {
        return;
    };
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    if let Some(favorite) = message["favorite"].as_bool() {
        crate::services::favorites::set(vec![(shop, object_id)], favorite, cx);
        return;
    }
    let pinned = message["pinned"].as_bool();
    let removed = message["removed"].as_bool() == Some(true);
    if pinned.is_none() && !removed {
        return;
    }
    let (db, api) = (crate::app::db(), crate::app::api());
    crate::ui_thread::spawn(
        "web-profile-library",
        move || {
            use hydra_core::library_actions as actions;
            if removed {
                return actions::remove_from_library(&db, &api, &shop, &object_id)
                    .map_err(|error| error.to_string());
            }
            let pinned = pinned.unwrap_or_default();
            let date = if pinned {
                serde_json::Value::String(actions::now_iso())
            } else {
                serde_json::Value::Null
            };
            actions::update_game_record(&db, &actions::game_key(&shop, &object_id), |game| {
                game.insert("isPinned".into(), serde_json::Value::Bool(pinned));
                game.insert("pinnedDate".into(), date);
            })
            .map(|_| ())
            .map_err(|error| error.to_string())
        },
        |result: Result<(), String>, cx| {
            if let Err(error) = result {
                log::error!("web profile: library change: {error}");
            }
            crate::shell::reload_library(cx);
        },
    );
}

/// A JSON message from the page (`ready`, `navigate`).
pub fn on_message(message: &str, cx: &mut App) {
    let Ok(message) = serde_json::from_str::<serde_json::Value>(message) else {
        return;
    };
    match message["type"].as_str() {
        Some("ready") => log::info!("web profile: ready in {}", LABEL),
        Some("navigate") => {
            let Some(web_path) = message["path"].as_str() else {
                return;
            };
            let path = app_path(web_path, message["title"].as_str());
            let modal = match message["modal"].as_str() {
                Some("options") => Some(crate::game::PageModal::Options("general")),
                Some("repacks") => Some(crate::game::PageModal::Repacks),
                _ => None,
            };
            if let (Some(modal), Some((shop, object_id))) = (modal, game_identity(&path)) {
                crate::game::request_modal(&shop, &object_id, modal);
            }
            let page = PAGE.with(|p| p.borrow().as_ref().and_then(WeakEntity::upgrade));
            if let Some(page) = page {
                page.update(cx, |_, cx| cx.emit(NavEvent::Navigate(path)));
            }
        }
        Some("library-changed") => library_changed(&message, cx),
        Some("hydra-cloud") => {
            crate::hydra_cloud::show(message["feature"].as_str().unwrap_or_default())
        }
        _ => {}
    }
}

pub(crate) fn redraw(cx: &mut App) {
    let page = PAGE.with(|p| p.borrow().as_ref().and_then(WeakEntity::upgrade));
    if let Some(page) = page {
        page.update(cx, |_, cx| cx.notify());
    }
}

pub struct WebProfilePage {
    path: Option<String>,
    focus: FocusHandle,
    origin: Rc<Cell<Point<Pixels>>>,
    _bounds: Option<Subscription>,
    _blur: Option<Subscription>,
}

impl EventEmitter<NavEvent> for WebProfilePage {}

impl WebProfilePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        PAGE.with(|p| *p.borrow_mut() = Some(weak));
        WebProfilePage {
            path: None,
            focus: cx.focus_handle(),
            origin: Rc::new(Cell::new(Point::default())),
            _bounds: None,
            _blur: None,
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
        if self._blur.is_none() {
            self._blur = Some(cx.on_blur(&self.focus, window, |_, _, _| backend::focus(false)));
        }
        let origin = self.origin.clone();
        let local = move |position: Point<Pixels>| {
            let at = position - origin.get();
            (f32::from(at.x), f32::from(at.y))
        };
        let ready = backend::ready();
        let focus = self.focus.clone();
        div()
            .id("web-profile")
            .size_full()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::hex(theme::BACKGROUND))
            .text_size(px(theme::BODY_SIZE))
            .text_color(theme::hex(theme::MUTED))
            .track_focus(&self.focus)
            .cursor(backend::cursor())
            .when(!ready, |page| page.child(format!("Perfil via {LABEL}")))
            .on_mouse_move({
                let local = local.clone();
                move |event: &MouseMoveEvent, _, _| {
                    backend::mouse_move(local(event.position), &event.modifiers)
                }
            })
            .on_hover(|hovered, _, _| {
                if !*hovered {
                    backend::leave();
                }
            })
            .on_any_mouse_down({
                let local = local.clone();
                move |event: &MouseDownEvent, window, cx| {
                    window.focus(&focus, cx);
                    backend::mouse_button(
                        local(event.position),
                        event.button,
                        true,
                        &event.modifiers,
                    )
                }
            })
            .on_scroll_wheel(move |event: &ScrollWheelEvent, _, _| {
                backend::scroll(local(event.position), event.delta, &event.modifiers)
            })
            .on_key_down(|event: &KeyDownEvent, _, cx| {
                backend::key(&event.keystroke, true);
                cx.stop_propagation();
            })
            .on_key_up(|event: &KeyUpEvent, _, _| backend::key(&event.keystroke, false))
            .child({
                let origin = self.origin.clone();
                canvas(
                    move |bounds: Bounds<Pixels>, window, _| {
                        origin.set(bounds.origin);
                        let frame = (
                            f32::from(bounds.origin.x),
                            f32::from(bounds.origin.y),
                            f32::from(bounds.size.width),
                            f32::from(bounds.size.height),
                        );
                        backend::set_frame(frame, window);
                    },
                    move |bounds, _, window, _| {
                        backend::paint(bounds, window);
                        window.on_mouse_event(move |event: &MouseDownEvent, phase, _, _| {
                            if phase == gpui::DispatchPhase::Capture
                                && !bounds.contains(&event.position)
                            {
                                backend::focus(false);
                            }
                        });
                        let local = move |position: Point<Pixels>| {
                            let at = position - bounds.origin;
                            (f32::from(at.x), f32::from(at.y))
                        };
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, _| {
                            if phase == gpui::DispatchPhase::Bubble {
                                backend::mouse_button(
                                    local(event.position),
                                    event.button,
                                    false,
                                    &event.modifiers,
                                );
                            }
                        });
                    },
                )
                .absolute()
                .size_full()
            })
    }
}

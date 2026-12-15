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
    App, Bounds, Context, Corners, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, KeyUpEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Point, Render, ScrollWheelEvent, StatefulInteractiveElement, Styled, Subscription, WeakEntity,
    Window, canvas, div, prelude::FluentBuilder, px,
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

#[cfg(target_os = "linux")]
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
        let image = backend::image();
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
            .when(image.is_none(), |page| {
                page.child(format!("Perfil via {LABEL}"))
            })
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
                        if let Some(image) = image {
                            let _ = window.paint_image(
                                bounds,
                                bounds,
                                Corners::default(),
                                0.0,
                                image,
                                0,
                                false,
                            );
                        }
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

mod backend;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    KeyUpEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render,
    ScrollWheelEvent, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, canvas,
    div, px,
};

use crate::nav::NavEvent;
use crate::theme;

const BRIDGE: &str = include_str!("bridge.js");

const HOST_CSS: &str = ".app-header, .app-footer, .bottom-nav, .chat-dock, \
main.app-shell > :not(article.container) { display: none !important; }";

thread_local! {
    static PAGE: RefCell<Option<WeakEntity<WebProfilePage>>> = const { RefCell::new(None) };
    static ORIGIN: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}

#[cfg(target_os = "linux")]
pub fn prepare() {
    if enabled() {
        backend::prepare();
    }
}

pub fn enabled() -> bool {
    backend::available()
        && !hydra_core::config::web_url().is_empty()
        && std::env::var("HYDRA_WEB_PROFILE").map_or(true, |v| v != "0")
}

fn bridge_script() -> String {
    let config = serde_json::json!({
        "apiBase": hydra_core::config::api_url().trim_end_matches('/'),
        "css": HOST_CSS,
    });
    BRIDGE.replace("__HYDRA_CONFIG__", &config.to_string())
}

fn url_for(path: &str) -> String {
    let language = crate::app::i18n().language().to_string();
    format!(
        "{}{path}?lng={}",
        hydra_core::config::web_url(),
        language_tag(&language)
    )
}

fn language_tag(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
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

fn send_token() {
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "web-profile-token",
        move || api.valid_access_token(),
        |token: Option<String>, _| {
            let token = serde_json::to_string(&token).unwrap_or_else(|_| "null".into());
            backend::evaluate(&format!(
                "window.__hydraHost && window.__hydraHost.token({token})"
            ));
        },
    );
}

fn context_menu(message: &serde_json::Value, cx: &mut App) {
    let (Some(shop), Some(object_id)) = (message["shop"].as_str(), message["objectId"].as_str())
    else {
        return;
    };
    let Some(game) = crate::app::find_library_game(shop, object_id) else {
        return;
    };
    let (left, top) = ORIGIN.with(Cell::get);
    let x = left + message["x"].as_f64().unwrap_or_default() as f32;
    let y = top + message["y"].as_f64().unwrap_or_default() as f32;
    backend::focus(false);
    crate::services::game_menu::show(Rc::new(game), x, y, None, cx);
}

pub fn on_message(message: &str, cx: &mut App) {
    let Ok(message) = serde_json::from_str::<serde_json::Value>(message) else {
        return;
    };
    match message["type"].as_str() {
        Some("token") => send_token(),
        Some("context-menu") => context_menu(&message, cx),
        Some("navigate") => {
            let Some(web_path) = message["path"].as_str() else {
                return;
            };
            let path = app_path(web_path, message["title"].as_str());
            let page = PAGE.with(|p| p.borrow().as_ref().and_then(WeakEntity::upgrade));
            if let Some(page) = page {
                page.update(cx, |_, cx| cx.emit(NavEvent::Navigate(path)));
            }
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
            backend::open(&url_for(pathname), &bridge_script(), cx);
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
                        ORIGIN.with(|o| {
                            o.set((f32::from(bounds.origin.x), f32::from(bounds.origin.y)))
                        });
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

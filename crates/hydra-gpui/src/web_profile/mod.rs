mod backend;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, DispatchPhase, EventEmitter, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Render, ScrollWheelEvent,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, canvas, div, px,
};
use reqwest::Url;

use crate::app::tr;
use crate::components::skeleton::skeleton;
use crate::components::{ButtonTheme, button};
use crate::nav::{Location, NavEvent};
use crate::theme;

const FEATURE: &str = "PROFILE_LAYOUT";

const BRIDGE: &str = include_str!("bridge.js");

const REFRESH: &str = "window.__hydraHost && window.__hydraHost.refresh()";

const LEAVE: &str = "window.__hydraHost && window.__hydraHost.leave()";

const SKELETON_LIMIT: Duration = Duration::from_secs(10);

const SAVE_LIMIT: Duration = Duration::from_secs(8);

const ERROR_GAP: f32 = 8.;
const ERROR_BUTTON_OFFSET: f32 = 8.;

const BLANK_PAGE: &str = "about:blank";

const HOST_CSS: &str = ".app-header, .app-footer, .bottom-nav, .chat-dock, \
main.app-shell > :not(article.container) { display: none !important; } \
html { cursor: default; } \
*:not(input, textarea, [contenteditable='true'], [contenteditable='true'] *) { \
user-select: none !important; -webkit-user-select: none !important; } \
img, a { -webkit-user-drag: none; } \
.user-reviews__review-content, .pending-moderation-badge, .profile-souvenir-lightbox__other-count { \
cursor: inherit !important; }";

thread_local! {
    static PAGE: RefCell<Option<WeakEntity<WebProfilePage>>> = const { RefCell::new(None) };
}

#[cfg(target_os = "linux")]
pub fn prepare() {
    if configured() {
        backend::prepare();
    }
}

fn configured() -> bool {
    backend::AVAILABLE && !hydra_core::config::web_url().is_empty()
}

pub fn enabled() -> bool {
    configured() && crate::services::features::enabled(FEATURE)
}

fn bridge_script() -> String {
    let config = serde_json::json!({
        "apiBase": hydra_core::config::api_url().trim_end_matches('/'),
        "css": HOST_CSS,
    });
    BRIDGE.replace("__HYDRA_CONFIG__", &config.to_string())
}

pub fn web_path(location: &Location) -> String {
    let user_id = location.segments().first().copied().unwrap_or_default();
    let param = |name| location.param(name).filter(|value| !value.is_empty());
    let mut parts = vec!["profile", user_id];
    if let Some(souvenir) = param("souvenir") {
        parts.extend(["souvenirs", souvenir]);
    } else if let Some(screenshot) = param("screenshot") {
        parts.extend(["screenshots", screenshot]);
    } else if param("edit").is_some() {
        parts.push("edit");
    } else if let Some(tab) = param("tab") {
        parts.push(tab);
    } else {
        return location.pathname.clone();
    }
    let Ok(mut url) = Url::parse("http://host") else {
        return location.pathname.clone();
    };
    if let Ok(mut segments) = url.path_segments_mut() {
        segments.clear().extend(parts);
    }
    url.path().to_string()
}

pub fn native_query(location: &Location) -> Vec<(String, String)> {
    let segments = location.segments();
    let user_id = segments.first().copied().unwrap_or_default();
    let query = match segments.get(1..).unwrap_or_default() {
        [] => return location.query.clone(),
        ["edit", ..] => "edit=profile".to_string(),
        ["souvenirs", item, ..] => format!("tab=souvenirs&souvenir={item}"),
        ["screenshots", item, ..] => format!("tab=screenshots&screenshot={item}"),
        [tab, ..] => format!("tab={tab}"),
    };
    Location::parse(&format!("/profile/{user_id}?{query}")).query
}

fn page_url(pathname: &str) -> Option<String> {
    let mut url = Url::parse(&hydra_core::config::web_url()).ok()?;
    let language = crate::app::i18n().language().to_string();
    url.query_pairs_mut().append_pair("lng", &language);
    url.set_fragment(Some(pathname));
    Some(url.into())
}

fn app_path(web_path: &str, title: Option<&str>) -> String {
    let parsed = Url::parse("http://host")
        .and_then(|base| base.join(web_path))
        .ok();
    let Some(parsed) = parsed else {
        return web_path.to_string();
    };
    let mut parts: Vec<&str> = parsed.path().trim_start_matches('/').split('/').collect();
    if parts.first() == Some(&"game") && parts.len() > 3 {
        if parts.last() == Some(&"achievements") {
            let user = parsed
                .query_pairs()
                .find(|(key, _)| key == "user")
                .map(|(_, value)| value.into_owned());
            return crate::nav::achievements_path(
                parts[1],
                parts[2],
                title.unwrap_or_default(),
                user.as_deref(),
            );
        }
        parts.truncate(3);
    }
    match parsed.query() {
        Some(query) => format!("/{}?{query}", parts.join("/")),
        None => format!("/{}", parts.join("/")),
    }
}

fn same_user(a: &str, b: &str) -> bool {
    let user = |path: &str| path.split('/').nth(2).map(str::to_string);
    user(a) == user(b)
}

fn current_page() -> Option<gpui::Entity<WebProfilePage>> {
    PAGE.with(|p| p.borrow().as_ref().and_then(WeakEntity::upgrade))
}

fn send_token() {
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "web-profile-token",
        move || {
            if hydra_core::test_mode::skip("web profile session") {
                return None;
            }
            api.valid_access_token()
        },
        |token: Option<String>, _| {
            let token = serde_json::to_string(&token).unwrap_or_else(|_| "null".into());
            backend::evaluate(&format!(
                "window.__hydraHost && window.__hydraHost.token({token})"
            ));
        },
    );
}

pub fn library_changed(cx: &mut App) {
    let Some(page) = current_page() else {
        return;
    };
    if page.read(cx).shown {
        backend::evaluate(REFRESH);
    }
}

fn show_game_menu(message: &serde_json::Value, cx: &mut App) {
    let (Some(shop), Some(object_id)) = (message["shop"].as_str(), message["objectId"].as_str())
    else {
        return;
    };
    let Some(game) = crate::app::find_library_game(shop, object_id) else {
        return;
    };
    let Some(page) = current_page() else {
        return;
    };
    let origin = page.read(cx).origin.get();
    let x = f32::from(origin.x) + message["x"].as_f64().unwrap_or_default() as f32;
    let y = f32::from(origin.y) + message["y"].as_f64().unwrap_or_default() as f32;
    backend::focus(false);
    crate::services::game_menu::show(Rc::new(game), x, y, None, cx);
}

fn navigate(message: &serde_json::Value, cx: &mut App) {
    let Some(web_path) = message["path"].as_str() else {
        return;
    };
    let path = app_path(web_path, message["title"].as_str());
    if let Some(page) = current_page() {
        page.update(cx, |_, cx| cx.emit(NavEvent::Navigate(path)));
    }
}

fn sign_out(cx: &mut App) {
    if hydra_core::test_mode::block("sign out") {
        return;
    }
    crate::services::auth::sign_out(cx);
    crate::components::toast::success(crate::app::tr("user_profile.successfully_signed_out"), cx);
    crate::shell::navigate("/", cx);
}

fn page_ready(message: &serde_json::Value, cx: &mut App) {
    let (Some(web_path), Some(page)) = (message["path"].as_str(), current_page()) else {
        return;
    };
    page.update(cx, |page, _| {
        page.ready = page.path.as_deref() == Some(web_path);
    });
}

fn page_rendered(cx: &mut App) {
    if let Some(page) = current_page() {
        page.update(cx, |page, cx| {
            if !page.shown {
                page.unload(cx);
            } else if page.ready {
                page.loading = None;
                cx.notify();
            }
        });
    }
}

fn page_idle(cx: &mut App) {
    match current_page() {
        Some(page) => page.update(cx, |page, cx| page.finish_leaving(cx)),
        None => backend::open(BLANK_PAGE, &bridge_script(), cx),
    }
}

fn reload(cx: &mut App) {
    if let Some(page) = current_page() {
        page.update(cx, |page, cx| page.reload(cx));
    }
}

fn load_failed(cx: &mut App) {
    if let Some(page) = current_page() {
        page.update(cx, |page, cx| {
            page.ready = false;
            page.leaving = None;
            page.loading = None;
            if page.shown {
                page.failed = true;
                cx.notify();
            } else {
                page.path = None;
            }
        });
    }
}

fn location_changed(message: &serde_json::Value, cx: &mut App) {
    let (Some(web_path), Some(page)) = (message["path"].as_str(), current_page()) else {
        return;
    };
    let path = web_path.to_string();
    let replace = message["replace"].as_bool().unwrap_or_default();
    page.update(cx, |page, cx| {
        if !page.ready {
            return;
        }
        page.path = Some(path.clone());
        if page.shown {
            cx.emit(if replace {
                NavEvent::Replace(path)
            } else {
                NavEvent::Navigate(path)
            });
        }
    });
}

fn on_message(message: &str, cx: &mut App) {
    let Ok(message) = serde_json::from_str::<serde_json::Value>(message) else {
        return;
    };
    match message["type"].as_str() {
        Some("token") => send_token(),
        Some("context-menu") => show_game_menu(&message, cx),
        Some("navigate") => navigate(&message, cx),
        Some("sign-out") => sign_out(cx),
        Some("profile-saved") => crate::app::reload_user(cx),
        Some("ready") => page_ready(&message, cx),
        Some("rendered") => page_rendered(cx),
        Some("idle") => page_idle(cx),
        Some("reload") => reload(cx),
        Some("location") => location_changed(&message, cx),
        _ => {}
    }
}

fn redraw(cx: &mut App) {
    if let Some(page) = current_page() {
        page.update(cx, |_, cx| cx.notify());
    }
}

pub struct WebProfilePage {
    path: Option<String>,
    ready: bool,
    shown: bool,
    failed: bool,
    leaving: Option<Instant>,
    loading: Option<Instant>,
    focus: FocusHandle,
    origin: Rc<Cell<Point<Pixels>>>,
    _blur: Option<Subscription>,
}

impl EventEmitter<NavEvent> for WebProfilePage {}

impl WebProfilePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        PAGE.with(|p| *p.borrow_mut() = Some(weak));
        WebProfilePage {
            path: None,
            ready: false,
            shown: false,
            failed: false,
            leaving: None,
            loading: None,
            focus: cx.focus_handle(),
            origin: Rc::new(Cell::new(Point::default())),
            _blur: None,
        }
    }

    pub fn open(&mut self, pathname: &str, cx: &mut Context<Self>) {
        let current = self.path.clone().unwrap_or_default();
        let kept = self.shown || self.loading.is_some();
        if !kept || (current != pathname && !(self.ready && same_user(&current, pathname))) {
            self.load(pathname, cx);
        } else if current != pathname {
            let path = serde_json::Value::from(pathname);
            backend::evaluate(&format!(
                "window.__hydraHost && window.__hydraHost.open({path})"
            ));
            self.path = Some(pathname.to_string());
        }
        self.shown = true;
        backend::show(cx);
        cx.notify();
    }

    fn load(&mut self, pathname: &str, cx: &mut Context<Self>) {
        self.path = Some(pathname.to_string());
        self.failed = false;
        self.start_loading(cx);
        self.leave(cx);
    }

    fn start_loading(&mut self, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.loading = Some(started);
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(SKELETON_LIMIT).await;
            let _ = page.update(cx, |page, cx| {
                if page.loading == Some(started) {
                    page.loading = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        if self.shown
            && let Some(path) = self.path.clone()
        {
            self.load(&path, cx);
            cx.notify();
        }
    }

    fn unload(&mut self, cx: &mut Context<Self>) {
        self.path = None;
        self.failed = false;
        self.loading = None;
        self.leave(cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        if self.leaving.is_some() {
            return;
        }
        let started = Instant::now();
        self.leaving = Some(started);
        if !std::mem::take(&mut self.ready) {
            self.finish_leaving(cx);
            return;
        }
        backend::evaluate(LEAVE);
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(SAVE_LIMIT).await;
            let _ = page.update(cx, |page, cx| {
                if page.leaving == Some(started) {
                    page.finish_leaving(cx);
                }
            });
        })
        .detach();
    }

    fn finish_leaving(&mut self, cx: &mut Context<Self>) {
        if self.leaving.take().is_none() {
            return;
        }
        let url = self.path.as_deref().and_then(page_url);
        if url.is_some() {
            self.start_loading(cx);
        }
        backend::open(url.as_deref().unwrap_or(BLANK_PAGE), &bridge_script(), cx);
        cx.notify();
    }

    pub fn prefetch(&mut self, user_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown {
            return;
        }
        let bounds = Bounds {
            origin: Point::default(),
            size: window.viewport_size(),
        };
        backend::set_frame(bounds, window);
        self.load(&format!("/profile/{user_id}"), cx);
    }

    pub fn account_changed(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.path.take() else {
            return;
        };
        self.ready = false;
        self.leaving = None;
        if self.shown {
            self.load(&path, cx);
        } else {
            backend::open(BLANK_PAGE, &bridge_script(), cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.shown) {
            self.unload(cx);
        }
        backend::hide(cx);
    }
}

impl Render for WebProfilePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .bg(theme::hex(theme::BACKGROUND))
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
                    if matches!(event.button, MouseButton::Navigate(_)) {
                        return;
                    }
                    if event.button == MouseButton::Middle {
                        cx.stop_propagation();
                    }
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
                        backend::set_frame(bounds, window);
                    },
                    move |bounds, _, window, _| {
                        backend::paint(bounds, window);
                        window.on_mouse_event(move |event: &MouseDownEvent, phase, _, _| {
                            if phase == DispatchPhase::Capture && !bounds.contains(&event.position)
                            {
                                backend::focus(false);
                            }
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, _| {
                            if phase == DispatchPhase::Bubble {
                                let at = event.position - bounds.origin;
                                backend::mouse_button(
                                    (f32::from(at.x), f32::from(at.y)),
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
            .children(self.loading.map(loading_skeleton))
            .children(self.failed.then(|| load_error(cx)))
    }
}

fn load_error(cx: &mut Context<WebProfilePage>) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .cursor_default()
        .bg(theme::hex(theme::BACKGROUND))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(ERROR_GAP))
        .child(
            div()
                .text_size(px(theme::HINT_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::hex(theme::MUTED))
                .child(tr("leaderboards.error_title")),
        )
        .child(
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(theme::hex(theme::BODY))
                .child(tr("leaderboards.error_description")),
        )
        .child(
            div().pt(px(ERROR_BUTTON_OFFSET)).child(
                button("web-profile-retry", ButtonTheme::Outline)
                    .small(true)
                    .label(tr("leaderboards.retry"))
                    .on_click(cx.listener(|page, _, _, cx| page.reload(cx))),
            ),
        )
}

fn loading_skeleton(started: Instant) -> impl IntoElement {
    let color = theme::hex(0x1c1c1c);
    let block = |width, height| skeleton(width, height, 8., started, color);
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(theme::hex(theme::BACKGROUND))
        .p(px(24.))
        .flex()
        .flex_col()
        .gap(px(24.))
        .child(block(None, 280.))
        .child(block(Some(360.), 28.))
        .child(
            div()
                .flex()
                .gap(px(24.))
                .child(div().flex_1().child(block(None, 420.)))
                .child(block(Some(280.), 420.)),
        )
}

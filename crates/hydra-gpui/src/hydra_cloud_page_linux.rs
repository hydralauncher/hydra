//! The Hydra Cloud modal's remote promo page on Linux (the Windows one is
//! hydra_cloud_page.rs, with the same functions). WebKitGTK can't draw
//! inside a GPUI surface, so:
//!
//! - X11: the webview is a child X window of the main window, placed over
//!   the frame (wry's `build_as_child`). As a child it moves, stacks and
//!   minimizes with the main window and is clipped to it;
//!   its corners stay square (the frame's 12px radius isn't cut out).
//! - Wayland (or a GDK that isn't on the same X server): a frameless GTK
//!   window of the frame's size, centered on the screen (Wayland doesn't
//!   let a client place its windows, and GTK can't make it transient for a
//!   GPUI surface), shown and hidden with the modal.
//!
//! As on Windows: it is created on the first open after the fade-in, then
//! kept; the live page shows only at full opacity (the frame shows #080808
//! while the overlay fades: there is no capture of the page here); the
//! close button, Escape and the `subscribe` message come from the shared
//! init script; the page is zoomed to the frame's width / 1536. GTK is
//! pumped from a GPUI task while the page exists.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, RenderImage, Window};
use gtk::prelude::*;
use serde_json::json;
use wry::WebViewBuilderExtUnix;
use wry::dpi::{PhysicalPosition, PhysicalSize};

use crate::services::auth_gtk;
use crate::ui_thread;

/// The remote page's design width.
const DESIGN_WIDTH: f32 = 1536.0;

const CLOUD_BACKDROP_FIX: &str = r#"
document.addEventListener("DOMContentLoaded", () => {
    for (const layer of document.querySelectorAll('.cloud-page__stage > div > div[style*="backdrop-filter:"]')) {
        layer.style.setProperty("backdrop-filter", "none");
        layer.style.setProperty("-webkit-backdrop-filter", "none");
    }
}, { once: true });
"#;

enum Surface {
    /// A child of the main X window.
    Child,
    /// Its own GTK window (Wayland).
    Window(gtk::Window),
}

struct Page {
    // dropped before its window
    webview: wry::WebView,
    _context: wry::WebContext,
    surface: Surface,
    loaded: bool,
    shown: bool,
    /// The frame (logical) it was last placed at.
    placed: Option<(f32, f32, f32, f32)>,
    zoom_width: f32,
}

#[derive(Default)]
struct State {
    page: Option<Page>,
    creating: bool,
    /// The frame (logical, the main window's client) and the main window's
    /// scale, from its last render.
    frame: (f32, f32, f32, f32),
    scale: f32,
    /// The main window's X window, when GPUI runs on X11.
    main_xid: Option<u32>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The page exists.
pub fn exists() -> bool {
    with(|s| s.page.is_some() || s.creating)
}

/// The page finished its first load.
pub fn loaded() -> bool {
    with(|s| s.page.as_ref().is_some_and(|p| p.loaded))
}

/// The main X window as wry wants a parent (an Xlib handle; GPUI hands out
/// an XCB one for the same window).
pub(crate) struct XlibParent(pub(crate) u32);

impl raw_window_handle::HasWindowHandle for XlibParent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let handle = raw_window_handle::XlibWindowHandle::new(self.0 as std::ffi::c_ulong);
        // SAFETY: the main window outlives the page (it is destroyed first).
        Ok(unsafe {
            raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Xlib(
                handle,
            ))
        })
    }
}

pub(crate) fn main_xid(window: &Window) -> Option<u32> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => Some(handle.window.get()),
        Ok(RawWindowHandle::Xlib(handle)) => Some(handle.window as u32),
        _ => None,
    }
}

/// GDK talks to an X server (wry's child webview needs it).
pub(crate) fn gdk_on_x11() -> bool {
    gtk::gdk::Display::default().is_some_and(|d| d.type_().name() == "GdkX11Display")
}

/// The first open: the webview, hidden until the page loads. `on_failed`
/// runs when the page can't be made (the frame's fallback).
pub fn create(src: String, origin: String, on_failed: fn(&mut App), cx: &mut App) {
    if exists() {
        return;
    }
    if !auth_gtk::ensure_gtk() {
        return on_failed(cx);
    }
    let ((x, y, w, h), scale, main_xid) = with(|s| {
        s.creating = true;
        (s.frame, s.scale.max(1.0), s.main_xid)
    });
    let ipc_origin = origin.clone();
    let nav_origin = origin;
    let mut context =
        wry::WebContext::new(hydra_db::paths::native_user_data().map(|d| d.join("WebKitGTK")));
    let builder = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_url(src.as_str())
        // the frame's background while the page paints
        .with_background_color((0x08, 0x08, 0x08, 0xff))
        .with_devtools(false)
        .with_hotkeys_zoom(false)
        .with_initialization_script(crate::hydra_cloud::page_init_script())
        .with_initialization_script(CLOUD_BACKDROP_FIX)
        .with_visible(false)
        .with_ipc_handler(move |request: wry::http::Request<String>| {
            // only messages from the page's origin
            let from = reqwest::Url::parse(&request.uri().to_string())
                .map(|u| u.origin().ascii_serialization())
                .unwrap_or_default();
            if from != ipc_origin {
                return;
            }
            let message = request.into_body();
            ui_thread::invoke(move |_| on_message(&message));
        })
        .with_navigation_handler(move |url: String| {
            // the page stays on its origin; anything else opens in the browser
            let same = reqwest::Url::parse(&url)
                .map(|u| u.origin().ascii_serialization() == nav_origin)
                .unwrap_or(false);
            if !same && (url.starts_with("http://") || url.starts_with("https://")) {
                crate::services::checkout::open_external(&url);
            }
            same || url == "about:blank"
        })
        // a new window opens in the browser instead
        .with_new_window_req_handler(|url, _| {
            if url.starts_with("http://") || url.starts_with("https://") {
                crate::services::checkout::open_external(&url);
            }
            wry::NewWindowResponse::Deny
        })
        .with_on_page_load_handler(|event, _url| {
            if matches!(event, wry::PageLoadEvent::Finished) {
                ui_thread::invoke(on_loaded);
            }
        });
    // HYDRA_DEV_CLOUD_PAGE_WINDOW=1: the Wayland path (its own window) on X11
    let as_child = gdk_on_x11() && std::env::var_os("HYDRA_DEV_CLOUD_PAGE_WINDOW").is_none();
    let built = match main_xid.filter(|_| as_child) {
        Some(xid) => builder
            .with_bounds(wry::Rect {
                position: PhysicalPosition::new((x * scale).round(), (y * scale).round()).into(),
                size: PhysicalSize::new((w * scale).round().max(1.0), (h * scale).round().max(1.0))
                    .into(),
            })
            .build_as_child(&XlibParent(xid))
            .map(|webview| (webview, Surface::Child)),
        None => {
            let window = gtk::Window::new(gtk::WindowType::Toplevel);
            window.set_title("Hydra Cloud");
            window.set_decorated(false);
            // Without a titlebar widget GTK 3 asks Wayland compositors for
            // their decorations even so, and KWin draws its title bar: an
            // empty one, never shown, keeps the window frameless.
            if !gdk_on_x11() {
                let titlebar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                titlebar.set_no_show_all(true);
                window.set_titlebar(Some(&titlebar));
            }
            window.set_skip_taskbar_hint(true);
            window.set_type_hint(gtk::gdk::WindowTypeHint::Dialog);
            window.set_position(gtk::WindowPosition::Center);
            window.set_default_size(w.max(1.0) as i32, h.max(1.0) as i32);
            let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
            window.add(&content);
            // the window manager's close is the modal's
            window.connect_delete_event(|window, _| {
                window.hide();
                ui_thread::invoke(|_| crate::hydra_cloud::close());
                gtk::glib::Propagation::Stop
            });
            builder.build_gtk(&content).map(|webview| {
                content.show_all();
                (webview, Surface::Window(window))
            })
        }
    };
    with(|s| s.creating = false);
    let (webview, surface) = match built {
        Ok(built) => built,
        Err(error) => {
            log::error!("hydra cloud webview: {error}");
            return on_failed(cx);
        }
    };
    with(|s| {
        s.page = Some(Page {
            webview,
            _context: context,
            surface,
            loaded: false,
            shown: false,
            placed: None,
            zoom_width: 0.0,
        })
    });
    // GTK and WebKit advance on the UI thread every 8ms from now on
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(8))
                .await;
            if !with(|s| s.page.is_some()) {
                break;
            }
            auth_gtk::pump();
        }
    })
    .detach();
    place();
}

/// The kept page goes; the next open makes a new one.
pub fn reset(_: &mut App) {
    let Some(Page {
        webview,
        _context,
        surface,
        ..
    }) = with(|s| s.page.take())
    else {
        return;
    };
    drop(webview);
    if let Surface::Window(window) = surface {
        // SAFETY: the webview in it is gone and nothing else holds the window.
        unsafe { window.destroy() };
    }
}

/// The frame from the main window's render: the page follows it.
pub fn set_frame(frame: (f32, f32, f32, f32), window: &mut Window) {
    let main_xid = main_xid(window);
    let scale = window.scale_factor();
    let changed = with(|s| {
        let changed = s.frame != frame || s.scale != scale;
        s.frame = frame;
        s.scale = scale;
        s.main_xid = main_xid;
        changed
    });
    if changed {
        place();
    }
}

/// The main window moved (a child moves with it; nothing to do).
pub fn main_moved() {}

/// Over the frame (X11: physical px in the main window), zoomed so the page
/// lays out at 1536 wide.
fn place() {
    let (frame, scale) = with(|s| (s.frame, s.scale.max(1.0)));
    let (x, y, w, h) = frame;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let zoom = with(|s| {
        let page = s.page.as_mut()?;
        if page.placed != Some(frame) {
            page.placed = Some(frame);
            match &page.surface {
                Surface::Child => {
                    let _ = page.webview.set_bounds(wry::Rect {
                        position: PhysicalPosition::new((x * scale).round(), (y * scale).round())
                            .into(),
                        size: PhysicalSize::new((w * scale).round(), (h * scale).round()).into(),
                    });
                }
                Surface::Window(window) => window.resize(w as i32, h as i32),
            }
        }
        if page.zoom_width != w {
            page.zoom_width = w;
            let _ = page.webview.zoom((w / DESIGN_WIDTH) as f64);
            return Some(w);
        }
        None
    });
    if zoom.is_some() {
        apply_zoom();
    }
}

/// The close button's zoom back to window pixels.
fn apply_zoom() {
    let w = with(|s| s.frame.2);
    if w > 0.0 {
        script(&format!(
            "window.__hydraCloud && window.__hydraCloud.zoom({});",
            w
        ));
    }
}

fn script(script: &str) {
    with(|s| {
        if let Some(page) = &s.page
            && page.loaded
        {
            let _ = page.webview.evaluate_script(script);
        }
    });
}

/// `{ source: "hydra", lang, feature }` to the loaded page.
pub fn sync(lang: &str, feature: &str) {
    let message = json!({ "source": "hydra", "lang": lang, "feature": feature });
    script(&format!("window.postMessage({message}, location.origin);"));
}

/// The page loaded: zoom and sync; show it if the modal is up.
fn on_loaded(cx: &mut App) {
    with(|s| {
        if let Some(page) = s.page.as_mut() {
            page.loaded = true;
            page.zoom_width = 0.0;
        }
    });
    place();
    crate::hydra_cloud::on_page_loaded(cx);
}

fn on_message(message: &str) {
    match message {
        // { source: "hydra-cloud", type: "subscribe" }: checkout, then close
        "subscribe" => crate::hydra_cloud::on_subscribe(),
        "close" => crate::hydra_cloud::close(),
        _ => {}
    }
}

/// The live page over the frame.
pub fn show() {
    with(|s| {
        if let Some(page) = s.page.as_mut() {
            page.placed = None;
            if !std::mem::replace(&mut page.shown, true) {
                let _ = page.webview.set_visible(true);
                if let Surface::Window(window) = &page.surface {
                    window.show_all();
                    window.present();
                }
            }
        }
    });
    place();
    auth_gtk::pump();
}

/// The page out of sight; the main window gets the focus back.
pub fn hide(cx: &mut App) {
    let hidden = with(|s| {
        let page = s.page.as_mut()?;
        if !std::mem::take(&mut page.shown) {
            return None;
        }
        let _ = page.webview.set_visible(false);
        if let Surface::Window(window) = &page.surface {
            window.hide();
        }
        Some(())
    });
    if hidden.is_some() {
        auth_gtk::pump();
        if let Some(main) = crate::shell::main_window(cx) {
            let _ = main.update(cx, |_, window, _| window.activate());
        }
    }
}

/// No capture of the page on Linux: the frame shows #080808 while the
/// overlay fades.
pub fn capture() -> Option<Arc<RenderImage>> {
    None
}

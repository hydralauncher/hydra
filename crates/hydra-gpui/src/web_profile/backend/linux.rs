//! WebKitGTK as a child X window of the main window over the page (X11),
//! or a frameless GTK window of the page's size (Wayland), like
//! hydra_cloud_page_linux.rs. GTK is pumped from a GPUI task.

use std::cell::RefCell;
use std::time::Duration;

use gpui::{App, Window};
use gtk::prelude::*;
use wry::WebViewBuilderExtUnix;
use wry::dpi::{PhysicalPosition, PhysicalSize};

use super::{open_outside, origin_of, same_origin};
use crate::services::auth_gtk;
use crate::ui_thread;

enum Surface {
    Child,
    Window(gtk::Window),
}

struct Page {
    webview: wry::WebView,
    _context: wry::WebContext,
    surface: Surface,
    placed: Option<(f32, f32, f32, f32)>,
}

#[derive(Default)]
struct State {
    page: Option<Page>,
    shown: bool,
    frame: (f32, f32, f32, f32),
    scale: f32,
    main_xid: Option<u32>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

struct XlibParent(u32);

impl raw_window_handle::HasWindowHandle for XlibParent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let handle = raw_window_handle::XlibWindowHandle::new(self.0 as std::ffi::c_ulong);
        Ok(unsafe {
            raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Xlib(
                handle,
            ))
        })
    }
}

fn gdk_on_x11() -> bool {
    gtk::gdk::Display::default().is_some_and(|d| d.type_().name() == "GdkX11Display")
}

fn physical(frame: (f32, f32, f32, f32), scale: f32) -> wry::Rect {
    let (x, y, w, h) = frame;
    wry::Rect {
        position: PhysicalPosition::new((x * scale).round(), (y * scale).round()).into(),
        size: PhysicalSize::new((w * scale).round().max(1.0), (h * scale).round().max(1.0)).into(),
    }
}

pub fn open(url: &str, cx: &mut App) {
    let loaded = with(|s| {
        s.page
            .as_ref()
            .map(|page| page.webview.load_url(url).is_ok())
    });
    if loaded.is_none() {
        create(url, cx);
    }
}

fn create(url: &str, cx: &mut App) {
    if !auth_gtk::ensure_gtk() {
        log::error!("web profile: GTK did not start");
        return;
    }
    let (frame, scale, main_xid) = with(|s| (s.frame, s.scale.max(1.0), s.main_xid));
    let origin = origin_of(url);
    let nav_origin = origin.clone();
    let mut context =
        wry::WebContext::new(hydra_db::paths::native_user_data().map(|d| d.join("WebKitGTK")));
    let builder = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url)
        .with_background_color((0x12, 0x12, 0x12, 0xff))
        .with_devtools(true)
        .with_visible(false)
        .with_ipc_handler(move |request: wry::http::Request<String>| {
            if origin_of(&request.uri().to_string()) != origin {
                return;
            }
            let message = request.into_body();
            ui_thread::invoke(move |cx| super::super::on_message(&message, cx));
        })
        .with_navigation_handler(move |url: String| {
            let same = same_origin(&url, &nav_origin);
            if !same {
                open_outside(&url);
            }
            same || url == "about:blank"
        })
        .with_new_window_req_handler(|url, _| {
            open_outside(&url);
            wry::NewWindowResponse::Deny
        });
    let built = match main_xid.filter(|_| gdk_on_x11()) {
        Some(xid) => builder
            .with_bounds(physical(frame, scale))
            .build_as_child(&XlibParent(xid))
            .map(|webview| (webview, Surface::Child)),
        None => {
            let window = gtk::Window::new(gtk::WindowType::Toplevel);
            window.set_title("Hydra — Perfil via WebKitGTK");
            window.set_default_size(frame.2.max(800.0) as i32, frame.3.max(600.0) as i32);
            let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
            window.add(&content);
            window.connect_delete_event(|window, _| {
                window.hide();
                gtk::glib::Propagation::Stop
            });
            builder.build_gtk(&content).map(|webview| {
                content.show_all();
                (webview, Surface::Window(window))
            })
        }
    };
    let (webview, surface) = match built {
        Ok(built) => built,
        Err(error) => {
            log::error!("web profile webview: {error}");
            return;
        }
    };
    with(|s| {
        s.page = Some(Page {
            webview,
            _context: context,
            surface,
            placed: None,
        })
    });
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
    apply();
}

pub fn set_frame(frame: (f32, f32, f32, f32), window: &mut Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let main_xid = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => Some(handle.window.get()),
        Ok(RawWindowHandle::Xlib(handle)) => Some(handle.window as u32),
        _ => None,
    };
    let scale = window.scale_factor();
    let changed = with(|s| {
        let changed = s.frame != frame || s.scale != scale;
        s.frame = frame;
        s.scale = scale;
        s.main_xid = main_xid;
        changed
    });
    if changed {
        apply();
    }
}

pub fn main_moved() {}

pub fn show(_cx: &mut App) {
    with(|s| {
        s.shown = true;
        if let Some(page) = s.page.as_mut() {
            page.placed = None;
        }
    });
    apply();
}

pub fn hide(_cx: &mut App) {
    with(|s| {
        s.shown = false;
        if let Some(page) = s.page.as_mut() {
            page.placed = None;
        }
    });
    apply();
}

fn apply() {
    with(|s| {
        let (frame, scale, shown) = (s.frame, s.scale.max(1.0), s.shown);
        let Some(page) = s.page.as_mut() else {
            return;
        };
        let _ = page.webview.set_visible(shown);
        match &page.surface {
            Surface::Child => {
                if shown && page.placed != Some(frame) && frame.2 > 0.0 && frame.3 > 0.0 {
                    page.placed = Some(frame);
                    let _ = page.webview.set_bounds(physical(frame, scale));
                }
            }
            Surface::Window(window) => {
                if shown {
                    window.show_all();
                } else {
                    window.hide();
                }
            }
        }
    });
    auth_gtk::pump();
}

//! WebKitGTK as a child X window of the main window over the page (X11),
//! or a frameless GTK window of the page's size (Wayland), like
//! hydra_cloud_page_linux.rs. GTK is pumped from a GPUI task.

use std::cell::RefCell;
use std::time::Duration;

use gpui::{App, Window};
use gtk::prelude::*;
use wry::WebViewBuilderExtUnix;
use wry::dpi::{PhysicalPosition, PhysicalSize};

use crate::hydra_cloud_page::{XlibParent, gdk_on_x11, main_xid};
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
    pending: Option<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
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
    if loaded.is_some() {
        return;
    }
    let waiting = auth_gtk::ensure_gtk() && gdk_on_x11() && with(|s| s.main_xid.is_none());
    if waiting {
        with(|s| s.pending = Some(url.to_string()));
        return;
    }
    create(url, cx);
}

fn create(url: &str, cx: &mut App) {
    if !auth_gtk::ensure_gtk() {
        log::error!("web profile: GTK did not start");
        return;
    }
    let (frame, scale, main_xid) = with(|s| (s.frame, s.scale.max(1.0), s.main_xid));
    let mut context =
        wry::WebContext::new(hydra_db::paths::native_user_data().map(|d| d.join("WebKitGTK")));
    let builder = super::page_handlers(
        wry::WebViewBuilder::new_with_web_context(&mut context).with_visible(false),
        url,
    );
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
    let target = (frame, window.scale_factor(), main_xid(window));
    let (changed, pending) = with(|s| {
        let before = (s.frame, s.scale);
        (s.frame, s.scale, s.main_xid) = target;
        let pending = s.main_xid.and(s.pending.take());
        (before != (target.0, target.1), pending)
    });
    if let Some(url) = pending {
        ui_thread::invoke(move |cx| create(&url, cx));
    }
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

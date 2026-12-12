//! The auth window on Linux.
//!
//! WebKitGTK can't be a child of a winit window on Wayland (and on X11 it
//! needs GTK anyway), so on Linux the auth site gets its own GTK window. The
//! desktop draws its title bar and borders, and the 600x640 web view fills
//! it. GTK is pumped from a GPUI task only while the window is open.

use std::cell::RefCell;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wry::WebViewBuilderExtUnix;

/// The web view's size.
const CONTENT_WIDTH: i32 = 600;
const CONTENT_HEIGHT: i32 = 640;

struct Open {
    window: gtk::Window,
    // Dropped before the window.
    webview: Option<wry::WebView>,
    _pump: gpui::Task<()>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static READY: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// gtk::init once, on the UI thread (the thread GPUI runs on). Its app id
/// (the program name) matches the desktop file, like the main window's.
pub(crate) fn ensure_gtk() -> bool {
    if let Some(ready) = READY.with(std::cell::Cell::get) {
        return ready;
    }
    glib::set_prgname(Some(super::taskbar_identity::APP_ID));
    log_glib_messages();
    let ready = match gtk::init() {
        Ok(()) => true,
        Err(error) => {
            log::error!("auth window: GTK failed to start: {error}");
            false
        }
    };
    READY.with(|r| r.set(Some(ready)));
    ready
}

/// GLib, GTK and WebKit messages (g_warning, g_critical, g_error) also go to
/// the app's log, before GLib prints them: a g_error aborts the process
/// right after, and the log only had "Fatal SIGABRT" with a backtrace
/// through g_log.
fn log_glib_messages() {
    glib::log_set_default_handler(|domain, level, message| {
        let domain = domain.unwrap_or("GLib");
        match level {
            glib::LogLevel::Error | glib::LogLevel::Critical => {
                log::error!("[GTK] {domain}: {message}")
            }
            glib::LogLevel::Warning => log::warn!("[GTK] {domain}: {message}"),
            _ => {}
        }
        glib::log_default_handler(Some(domain), level, Some(message));
    });
}

/// Advance GTK (and WebKit's IPC on the default main context) without blocking.
pub(crate) fn pump() {
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

fn defer_close() {
    crate::ui_thread::invoke(super::auth_window::close);
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

/// Bring the open window forward.
pub fn present() {
    OPEN.with(|o| {
        if let Some(open) = o.borrow().as_ref() {
            open.window.present();
        }
    });
}

/// The window, then the auth site in it.
pub fn open(url: &str, on_navigation: fn(String) -> bool, cx: &mut gpui::App) {
    if is_open() {
        present();
        return;
    }
    if !ensure_gtk() {
        return;
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Hydra");
    window.set_resizable(false);
    window.set_position(gtk::WindowPosition::Center);
    window.set_default_size(CONTENT_WIDTH, CONTENT_HEIGHT);
    if let Some(icon) = window_icon() {
        window.set_icon(Some(&icon));
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_size_request(CONTENT_WIDTH, CONTENT_HEIGHT);
    window.add(&content);
    // the title bar's close button, Alt+F4 and the like
    window.connect_delete_event(|_, _| {
        defer_close();
        glib::Propagation::Stop
    });
    window.show_all();

    let webview = wry::WebViewBuilder::new()
        .with_url(url)
        .with_background_color((0x1c, 0x1c, 0x1c, 0xff))
        .with_general_autofill_enabled(false)
        .with_navigation_handler(on_navigation)
        .with_new_window_req_handler(super::auth_window::on_new_window)
        .build_gtk(&content);
    let webview = match webview {
        Ok(webview) => webview,
        Err(error) => {
            log::error!("auth webview: {error}");
            // SAFETY: the window is ours and nothing else holds it.
            unsafe { window.destroy() };
            pump();
            return;
        }
    };
    content.show_all();
    // GTK and WebKit advance on the UI thread every 8ms while the window is open
    let pump_timer = cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(8))
                .await;
            if !is_open() {
                break;
            }
            pump();
        }
    });
    OPEN.with(|o| {
        *o.borrow_mut() = Some(Open {
            window,
            webview: Some(webview),
            _pump: pump_timer,
        })
    });
}

/// The app icon, for the auth window too.
fn window_icon() -> Option<gtk::gdk_pixbuf::Pixbuf> {
    static ICON: &[u8] = include_bytes!("../../../../resources/icon.png");
    let image = image::load_from_memory(ICON)
        .ok()?
        .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    let (width, height) = image.dimensions();
    let bytes = glib::Bytes::from_owned(image.into_raw());
    Some(gtk::gdk_pixbuf::Pixbuf::from_bytes(
        &bytes,
        gtk::gdk_pixbuf::Colorspace::Rgb,
        true,
        8,
        width as i32,
        height as i32,
        width as i32 * 4,
    ))
}

/// Close and forget the window (the webview first).
pub fn close() {
    let open = OPEN.with(|o| o.borrow_mut().take());
    if let Some(mut open) = open {
        drop(open.webview.take());
        // SAFETY: the window is ours and nothing else holds it.
        unsafe { open.window.destroy() };
        // let GTK process the destruction before the pump stops
        pump();
    }
}

//! WebView2 in a borderless popup owned by the main window and placed over
//! the page (GPUI's composition layer covers child windows). Hidden is an
//! empty window region, so it comes back at once.

use std::cell::RefCell;

use gpui::{App, Window};

use super::{open_outside, origin_of, same_origin};
use crate::hydra_cloud_page::native;
use crate::services::webview_host::{self, Host, Spec};
use crate::ui_thread;

struct Page {
    host: Host,
    hwnd: isize,
    placed: Option<(i32, i32, i32, i32)>,
}

#[derive(Default)]
struct State {
    page: Option<Page>,
    creating: bool,
    pending_url: Option<String>,
    shown: bool,
    frame: (f32, f32, f32, f32),
    scale: f32,
    main: isize,
    placing: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

pub fn open(url: &str, cx: &mut App) {
    let loaded = with(|s| {
        if let Some(page) = &s.page {
            let _ = page.host.webview.load_url(url);
            return true;
        }
        s.pending_url = Some(url.to_string());
        s.creating
    });
    if !loaded {
        create(cx);
    }
}

fn create(cx: &mut App) {
    let Some(url) = with(|s| {
        s.creating = true;
        s.pending_url.take()
    }) else {
        return;
    };
    let (_, _, w, h) = with(|s| s.frame);
    let origin = origin_of(&url);
    let nav_origin = origin.clone();
    let spec = Spec {
        title: "Hydra profile".into(),
        size: (w.max(1.0) as f64, h.max(1.0) as f64),
        hidden: false,
        overlay: true,
        screen: None,
        surface: "web_profile",
        profile: hydra_db::paths::native_user_data().map(|d| d.join("WebView2")),
        on_closed: None,
    };
    webview_host::create(
        spec,
        Box::new(move |builder| {
            builder
                .with_url(url.as_str())
                .with_background_color((0x12, 0x12, 0x12, 0xff))
                .with_devtools(true)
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
                })
        }),
        cx,
        move |result, cx| {
            with(|s| s.creating = false);
            let host = match result {
                Ok(host) => host,
                Err(error) => {
                    log::error!("web profile webview: {error}");
                    return;
                }
            };
            let Some(hwnd) = host.hwnd(cx) else {
                host.close(cx);
                return;
            };
            native::own(hwnd, with(|s| s.main));
            native::set_region(hwnd, None);
            let pending = with(|s| {
                s.page = Some(Page {
                    host,
                    hwnd,
                    placed: None,
                });
                s.pending_url.take()
            });
            if let Some(url) = pending {
                open(&url, cx);
            }
            place();
        },
    );
}

pub fn set_frame(frame: (f32, f32, f32, f32), window: &mut Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let main = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    };
    let scale = window.scale_factor();
    let changed = with(|s| {
        let changed = s.frame != frame || s.scale != scale || s.main != main;
        s.frame = frame;
        s.scale = scale;
        s.main = main;
        changed
    });
    if changed {
        place();
    }
}

pub fn main_moved() {
    with(|s| {
        if let Some(page) = s.page.as_mut() {
            page.placed = None;
        }
    });
    place();
}

pub fn show(_cx: &mut App) {
    with(|s| {
        s.shown = true;
        if let Some(page) = s.page.as_mut() {
            page.placed = None;
        }
    });
    place();
}

pub fn hide(cx: &mut App) {
    let hidden = with(|s| {
        if !std::mem::take(&mut s.shown) {
            return None;
        }
        let page = s.page.as_mut()?;
        native::set_region(page.hwnd, None);
        page.placed = None;
        Some(())
    });
    if hidden.is_some()
        && let Some(main) = crate::shell::main_window(cx)
    {
        let _ = main.update(cx, |_, window, _| window.activate());
    }
}

fn place() {
    if with(|s| std::mem::replace(&mut s.placing, true)) {
        return;
    }
    ui_thread::defer(place_now);
}

fn place_now() {
    with(|s| s.placing = false);
    let (frame, scale, main, shown) = with(|s| (s.frame, s.scale, s.main, s.shown));
    let (x, y, w, h) = frame;
    if !shown || w <= 0.0 || h <= 0.0 || main == 0 {
        return;
    }
    let Some((sx, sy)) =
        native::client_to_screen(main, (x * scale).round() as i32, (y * scale).round() as i32)
    else {
        return;
    };
    let rect = (
        sx,
        sy,
        (w * scale).round() as i32,
        (h * scale).round() as i32,
    );
    with(|s| {
        let Some(page) = s.page.as_mut() else {
            return;
        };
        if page.placed != Some(rect) {
            page.placed = Some(rect);
            let (left, top, right, bottom) = frame_insets(page.hwnd);
            let (x, y, w, h) = rect;
            native::move_to(
                page.hwnd,
                (x - left, y - top, w + left + right, h + top + bottom),
            );
            show_client(page.hwnd, (left, top, w, h));
        }
    });
}

fn frame_insets(hwnd: isize) -> (i32, i32, i32, i32) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};
    let mut window = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut client = window;
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: a window of this process and valid out pointers.
    let ok = unsafe {
        GetWindowRect(hwnd as _, &mut window) != 0
            && GetClientRect(hwnd as _, &mut client) != 0
            && ClientToScreen(hwnd as _, &mut origin) != 0
    };
    if !ok {
        return (0, 0, 0, 0);
    }
    let left = origin.x - window.left;
    let top = origin.y - window.top;
    let right = window.right - origin.x - client.right;
    let bottom = window.bottom - origin.y - client.bottom;
    (left.max(0), top.max(0), right.max(0), bottom.max(0))
}

fn show_client(hwnd: isize, (x, y, w, h): (i32, i32, i32, i32)) {
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, HGDIOBJ, SetWindowRgn};
    // SAFETY: plain GDI region calls on a window of this process.
    unsafe {
        let region = CreateRectRgn(x, y, x + w, y + h);
        if !region.is_null() && SetWindowRgn(hwnd as _, region, 1) == 0 {
            DeleteObject(region as HGDIOBJ);
        }
    }
}

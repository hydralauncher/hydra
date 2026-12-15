//! The Hydra Cloud modal's remote promo page (Windows). GPUI draws through a
//! DirectComposition layer that sits above child windows, so the page lives
//! in a borderless popup window of its own (webview_host.rs, `overlay`),
//! owned by the main window and placed over the frame. Owned, it stays above
//! the main window, minimizes with it, and stays off the taskbar.
//!
//! The page:
//! - it is created on the first open, after the 0.2s fade-in (WebView2 pumps
//!   messages while it creates its controller and would stall the fade),
//!   then kept, so later opens are instant;
//! - hidden means an empty window region, not a hidden window, so the page
//!   has a frame ready the moment it is shown;
//! - the fades can't be done by the page: while the overlay fades, the frame
//!   shows a capture of the page, and the live page shows only at full
//!   opacity (captured again when the modal closes);
//! - the close button and Escape are the page's own (injected), and the
//!   page's `subscribe` message, posted to `window.parent`, is relayed.
//!
//! The page is zoomed to the frame's width / 1536 so it lays out at
//! 1536x836, its design size.

use std::cell::RefCell;
use std::sync::Arc;

use gpui::{App, RenderImage, Window};
use serde_json::json;

use crate::services::webview_host::{self, Host, Spec};
use crate::ui_thread;

/// The remote page's design width.
const DESIGN_WIDTH: f32 = 1536.0;

/// The frame's border-radius.
const RADIUS: f32 = 12.0;

struct Page {
    host: Host,
    hwnd: isize,
    /// The page finished its first load.
    loaded: bool,
    /// On screen (else hidden by an empty window region).
    shown: bool,
    /// The physical screen rect it was last placed at.
    placed: Option<(i32, i32, i32, i32)>,
    /// The frame's logical width it was last zoomed for.
    zoom_width: f32,
}

#[derive(Default)]
struct State {
    page: Option<Page>,
    creating: bool,
    /// [`reset`] while it is created: it goes as soon as it is there.
    discard: bool,
    /// The frame (logical, the main window's client) and the main window's
    /// scale, from its last render.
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

/// The page exists.
pub fn exists() -> bool {
    with(|s| s.page.is_some() || s.creating)
}

/// The page finished its first load.
pub fn loaded() -> bool {
    with(|s| s.page.as_ref().is_some_and(|p| p.loaded))
}

/// The first open: the popup and its webview, hidden until the page loads.
/// `on_failed` runs when the page can't be made (the frame's fallback).
pub fn create(src: String, origin: String, on_failed: fn(&mut App), cx: &mut App) {
    if exists() {
        return;
    }
    let (_, _, w, h) = with(|s| {
        s.creating = true;
        s.discard = false;
        s.frame
    });
    let ipc_origin = origin.clone();
    let nav_origin = origin;
    let spec = Spec {
        title: "Hydra Cloud".into(),
        size: (w.max(1.0) as f64, h.max(1.0) as f64),
        hidden: false,
        overlay: true,
        screen: None,
        surface: "hydra_cloud",
        profile: hydra_db::paths::native_user_data().map(|d| d.join("WebView2")),
        on_closed: None,
    };
    webview_host::create(
        spec,
        Box::new(move |builder| {
            use wry::WebViewBuilderExtWindows;
            builder
                .with_url(src.as_str())
                // the frame's background while the page paints
                .with_background_color((0x08, 0x08, 0x08, 0xff))
                .with_devtools(false)
                .with_hotkeys_zoom(false)
                .with_initialization_script(crate::hydra_cloud::page_init_script())
                .with_default_context_menus(false)
                .with_browser_accelerator_keys(false)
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
                    // the page stays on its origin; anything else opens in
                    // the browser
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
                })
        }),
        cx,
        move |result, cx| {
            with(|s| s.creating = false);
            let host = match result {
                Ok(host) => host,
                Err(error) => {
                    log::error!("hydra cloud webview: {error}");
                    return on_failed(cx);
                }
            };
            let Some(hwnd) = host.hwnd(cx).filter(|_| !with(|s| s.discard)) else {
                host.close(cx);
                return on_failed(cx);
            };
            let main = with(|s| s.main);
            native::own(hwnd, main);
            native::set_region(hwnd, None);
            with(|s| {
                s.page = Some(Page {
                    host,
                    hwnd,
                    loaded: false,
                    shown: false,
                    placed: None,
                    zoom_width: 0.0,
                })
            });
            place();
        },
    );
}

/// The kept page goes; the next open makes a new one.
pub fn reset(cx: &mut App) {
    let page = with(|s| {
        s.discard = s.creating;
        s.page.take()
    });
    if let Some(page) = page {
        page.host.close(cx);
    }
}

/// The frame from the main window's render: the page follows it.
pub fn set_frame(frame: (f32, f32, f32, f32), window: &mut Window) {
    let main = native::main_hwnd(window);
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

/// The main window moved: the page goes with it.
pub fn main_moved() {
    with(|s| {
        if let Some(page) = s.page.as_mut() {
            page.placed = None;
        }
    });
    place();
}

/// The popup over the frame (physical px), zoomed so the page lays out at
/// 1536 wide; the rounded region follows the size while shown.
fn place() {
    if with(|s| std::mem::replace(&mut s.placing, true)) {
        return;
    }
    ui_thread::defer(place_now);
}

fn place_now() {
    with(|s| s.placing = false);
    let (frame, scale, main) = with(|s| (s.frame, s.scale, s.main));
    let (x, y, w, h) = frame;
    if w <= 0.0 || h <= 0.0 || main == 0 {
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
    let (hwnd, moved, shown) = with(|s| {
        let Some(page) = s.page.as_mut() else {
            return (0, false, false);
        };
        let moved = page.placed != Some(rect);
        page.placed = Some(rect);
        (page.hwnd, moved, page.shown)
    });
    if hwnd != 0 && moved {
        native::move_to(hwnd, rect);
        if shown {
            native::set_region(
                hwnd,
                Some((rect.2, rect.3, (RADIUS * scale).round() as i32)),
            );
        }
    }
    let zoom = with(|s| {
        let page = s.page.as_mut()?;
        if page.zoom_width != w {
            page.zoom_width = w;
            let _ = page.host.webview.zoom((w / DESIGN_WIDTH) as f64);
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
            let _ = page.host.webview.evaluate_script(script);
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
            page.shown = true;
            // the window may have changed size while the page was hidden
            page.placed = None;
        }
    });
    place();
}

/// The page out of sight (an empty region); the main window gets the focus
/// back.
pub fn hide(cx: &mut App) {
    let hidden = with(|s| {
        let page = s.page.as_mut()?;
        if !std::mem::take(&mut page.shown) {
            return None;
        }
        native::set_region(page.hwnd, None);
        Some(())
    });
    if hidden.is_some()
        && let Some(main) = crate::shell::main_window(cx)
    {
        let _ = main.update(cx, |_, window, _| window.activate());
    }
}

/// The live page as an image (BGRA, as RenderImage keeps it), for the
/// fade-out and the next fade-in.
pub fn capture() -> Option<Arc<RenderImage>> {
    let (hwnd, rect) = with(|s| {
        let page = s.page.as_ref().filter(|p| p.shown)?;
        Some((page.hwnd, page.placed?))
    })?;
    let (width, height, bgra) = native::capture(hwnd, rect)?;
    let buffer = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(width, height, bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// Win32: ownership, placement, the window region and a screen capture.
pub(crate) mod native {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, ClientToScreen,
        CreateCompatibleDC, CreateDIBSection, CreateRectRgn, CreateRoundRectRgn, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GetDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject, SetWindowRgn,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GWLP_HWNDPARENT, GetAncestor, HWND_NOTOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
        WindowFromPoint,
    };

    fn hwnd(value: isize) -> HWND {
        value as HWND
    }

    /// Owned by the main window (above it, minimized with it) and no longer
    /// topmost (GPUI makes popups topmost).
    pub fn own(window: isize, owner: isize) {
        // SAFETY: both windows belong to this process and are alive.
        unsafe {
            SetWindowLongPtrW(hwnd(window), GWLP_HWNDPARENT, owner);
            SetWindowPos(
                hwnd(window),
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn main_hwnd(window: &gpui::Window) -> isize {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            _ => 0,
        }
    }

    pub fn client_to_screen(window: isize, x: i32, y: i32) -> Option<(i32, i32)> {
        let mut point = POINT { x, y };
        // SAFETY: a window of this process and a valid point.
        (unsafe { ClientToScreen(hwnd(window), &mut point) } != 0).then_some((point.x, point.y))
    }

    pub fn move_to(window: isize, (x, y, w, h): (i32, i32, i32, i32)) {
        // SAFETY: a window of this process.
        unsafe {
            SetWindowPos(
                hwnd(window),
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
            );
        }
    }

    /// `Some((width, height, radius))` in physical px, or None for an empty
    /// region. The window owns the region afterwards.
    pub fn set_region(window: isize, shown: Option<(i32, i32, i32)>) {
        // SAFETY: plain GDI region calls on a window of this process.
        unsafe {
            let region = match shown {
                Some((w, h, r)) => CreateRoundRectRgn(0, 0, w + 1, h + 1, r * 2, r * 2),
                None => CreateRectRgn(0, 0, 0, 0),
            };
            if !region.is_null() && SetWindowRgn(hwnd(window), region, 1) == 0 {
                DeleteObject(region as HGDIOBJ);
            }
        }
    }

    /// What is on screen at `rect` (physical, screen) as BGRA with full
    /// alpha, when the page (or the main window at its rounded corners) is
    /// what shows there.
    pub fn capture(page: isize, rect: (i32, i32, i32, i32)) -> Option<(u32, u32, Vec<u8>)> {
        let (x, y, w, h) = rect;
        if w <= 0 || h <= 0 {
            return None;
        }
        // SAFETY: GDI objects created and released here; the DIB's bits are
        // read while it is alive.
        unsafe {
            // nothing else covers the page: its center and inner corners
            for (px, py) in [
                (x + w / 2, y + h / 2),
                (x + 16, y + 16),
                (x + w - 17, y + h - 17),
            ] {
                let hit = WindowFromPoint(POINT { x: px, y: py });
                if hit.is_null() || GetAncestor(hit, GA_ROOT) != hwnd(page) {
                    return None;
                }
            }
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(screen);
            if dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen);
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // top-down rows
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                ReleaseDC(std::ptr::null_mut(), screen);
                return None;
            }
            let old = SelectObject(dc, bitmap as HGDIOBJ);
            let ok = BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
            let out = ok.then(|| {
                let src = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                let mut out = src.to_vec();
                for px in out.chunks_exact_mut(4) {
                    px[3] = 255;
                }
                out
            });
            SelectObject(dc, old);
            DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
            out.map(|out| (w as u32, h as u32, out))
        }
    }
}

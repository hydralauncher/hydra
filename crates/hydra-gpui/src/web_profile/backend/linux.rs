use std::sync::OnceLock;

use gpui::Window;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt};
use x11rb::rust_connection::RustConnection;

fn connection() -> Option<&'static RustConnection> {
    static CONNECTION: OnceLock<Option<RustConnection>> = OnceLock::new();
    CONNECTION
        .get_or_init(|| x11rb::connect(None).ok().map(|(conn, _)| conn))
        .as_ref()
}

pub fn main_handle(window: &mut Window) -> u64 {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get() as u64,
        Ok(RawWindowHandle::Xlib(handle)) => handle.window as u64,
        _ => 0,
    }
}

pub fn rect(
    _main: u64,
    (x, y, w, h): (f32, f32, f32, f32),
    scale: f32,
) -> Option<(i32, i32, i32, i32)> {
    Some((
        (x * scale).round() as i32,
        (y * scale).round() as i32,
        (w * scale).round().max(1.0) as i32,
        (h * scale).round().max(1.0) as i32,
    ))
}

pub fn window_info(main: u64, frame: (f32, f32, f32, f32), scale: f32) -> cef::WindowInfo {
    let (x, y, width, height) = if main == 0 {
        (0, 0, 1280, 800)
    } else {
        rect(main, frame, scale).unwrap_or((0, 0, 1280, 800))
    };
    cef::WindowInfo {
        window_name: cef::CefString::from("Hydra — Perfil via CEF"),
        parent_window: main as _,
        bounds: cef::Rect {
            x,
            y,
            width,
            height,
        },
        runtime_style: cef::RuntimeStyle::ALLOY,
        ..Default::default()
    }
}

pub fn adopt(_handle: u64, _main: u64) {}

pub fn place(handle: u64, (x, y, w, h): (i32, i32, i32, i32)) {
    let Some(conn) = connection() else {
        return;
    };
    let window = handle as u32;
    let _ = conn.configure_window(
        window,
        &ConfigureWindowAux::new()
            .x(x)
            .y(y)
            .width(w as u32)
            .height(h as u32),
    );
    let _ = conn.map_window(window);
    let _ = conn.flush();
}

pub fn hide(handle: u64) {
    let Some(conn) = connection() else {
        return;
    };
    let _ = conn.unmap_window(handle as u32);
    let _ = conn.flush();
}

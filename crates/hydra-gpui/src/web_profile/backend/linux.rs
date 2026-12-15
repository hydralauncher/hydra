use std::cell::Cell;
use std::sync::OnceLock;

use gpui::Window;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt, CreateWindowAux, WindowClass};
use x11rb::rust_connection::RustConnection;

thread_local! {
    static HOLDER: Cell<u32> = const { Cell::new(0) };
}

fn connection() -> Option<&'static (RustConnection, usize)> {
    static CONNECTION: OnceLock<Option<(RustConnection, usize)>> = OnceLock::new();
    CONNECTION
        .get_or_init(|| x11rb::connect(None).ok())
        .as_ref()
}

fn holder(main: u64, (x, y, w, h): (i32, i32, i32, i32)) -> u32 {
    let existing = HOLDER.with(Cell::get);
    if existing != 0 {
        return existing;
    }
    let Some((conn, screen)) = connection() else {
        return main as u32;
    };
    let Some(screen) = conn.setup().roots.get(*screen) else {
        return main as u32;
    };
    let Ok(id) = conn.generate_id() else {
        return main as u32;
    };
    let aux = CreateWindowAux::new()
        .background_pixel(0x121212)
        .border_pixel(0)
        .colormap(screen.default_colormap);
    let created = conn.create_window(
        screen.root_depth,
        id,
        main as u32,
        x as i16,
        y as i16,
        w.max(1) as u16,
        h.max(1) as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        &aux,
    );
    if created.is_err() || conn.flush().is_err() {
        return main as u32;
    }
    HOLDER.with(|h| h.set(id));
    id
}

pub fn main_handle(window: &mut Window) -> u64 {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get() as u64,
        Ok(RawWindowHandle::Xlib(handle)) => handle.window,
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
    let target = if main == 0 {
        (0, 0, 1280, 800)
    } else {
        rect(main, frame, scale).unwrap_or((0, 0, 1280, 800))
    };
    let parent = if main == 0 { 0 } else { holder(main, target) };
    let (x, y) = if parent == main as u32 {
        (target.0, target.1)
    } else {
        (0, 0)
    };
    cef::WindowInfo {
        window_name: cef::CefString::from("Hydra — Perfil via CEF"),
        parent_window: parent as _,
        bounds: cef::Rect {
            x,
            y,
            width: target.2,
            height: target.3,
        },
        runtime_style: cef::RuntimeStyle::ALLOY,
        ..Default::default()
    }
}

pub fn adopt(_handle: u64, _main: u64) {}

pub fn place(handle: u64, (x, y, w, h): (i32, i32, i32, i32)) {
    let Some((conn, _)) = connection() else {
        return;
    };
    let size = ConfigureWindowAux::new().width(w as u32).height(h as u32);
    let holder = HOLDER.with(Cell::get);
    let (outer, inner) = if holder == 0 {
        (handle as u32, None)
    } else {
        (holder, Some(handle as u32))
    };
    let _ = conn.configure_window(outer, &size.x(x).y(y));
    if let Some(inner) = inner {
        let _ = conn.configure_window(inner, &size.x(0).y(0));
        let _ = conn.map_window(inner);
    }
    let _ = conn.map_window(outer);
    let _ = conn.flush();
}

pub fn hide(handle: u64) {
    let Some((conn, _)) = connection() else {
        return;
    };
    let holder = HOLDER.with(Cell::get);
    let _ = conn.unmap_window(if holder == 0 { handle as u32 } else { holder });
    let _ = conn.flush();
}

use gpui::Window;

use crate::hydra_cloud_page::native;

const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

pub fn main_handle(window: &mut Window) -> u64 {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get() as u64,
        _ => 0,
    }
}

pub fn rect(
    main: u64,
    (x, y, w, h): (f32, f32, f32, f32),
    scale: f32,
) -> Option<(i32, i32, i32, i32)> {
    let (sx, sy) = native::client_to_screen(
        main as isize,
        (x * scale).round() as i32,
        (y * scale).round() as i32,
    )?;
    Some((
        sx,
        sy,
        (w * scale).round().max(1.0) as i32,
        (h * scale).round().max(1.0) as i32,
    ))
}

pub fn window_info(main: u64, frame: (f32, f32, f32, f32), scale: f32) -> cef::WindowInfo {
    let (x, y, width, height) = rect(main, frame, scale).unwrap_or((0, 0, 1280, 800));
    cef::WindowInfo {
        style: WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
        ex_style: WS_EX_TOOLWINDOW,
        window_name: cef::CefString::from("Hydra profile"),
        parent_window: cef::sys::HWND(main as usize as *mut _),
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

pub fn adopt(handle: u64, main: u64) {
    native::own(handle as isize, main as isize);
    native::set_region(handle as isize, None);
}

pub fn place(handle: u64, rect: (i32, i32, i32, i32)) {
    native::move_to(handle as isize, rect);
    native::set_region(handle as isize, Some((rect.2, rect.3, 0)));
}

pub fn hide(handle: u64) {
    native::set_region(handle as isize, None);
}

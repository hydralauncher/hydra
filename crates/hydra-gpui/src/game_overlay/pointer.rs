use hydra_capture::screenshot_input::OverlayPreview;
use hydra_launch::overlay::SessionHandle;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
        WindowsAndMessaging::{
            GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
        },
    },
};

use super::{layout::Layout, panel};

pub fn down() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) < 0 }
}

pub fn hit(session: &SessionHandle, layout: Layout) -> Option<OverlayPreview> {
    let panel = layout.panel?;
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if !session.has_member(pid) {
        return None;
    }
    let mut cursor = POINT::default();
    let mut client = RECT::default();
    if unsafe {
        GetCursorPos(&mut cursor) == 0
            || ScreenToClient(hwnd, &mut cursor) == 0
            || GetClientRect(hwnd, &mut client) == 0
    } {
        return None;
    }
    let (width, height) = (client.right - client.left, client.bottom - client.top);
    if width <= 0
        || height <= 0
        || cursor.x < 0
        || cursor.y < 0
        || cursor.x >= width
        || cursor.y >= height
    {
        return None;
    }
    let x = cursor.x as f32 * layout.placement.canvas_width as f32 / width as f32;
    let y = cursor.y as f32 * layout.placement.canvas_height as f32 / height as f32;
    panel::button_at(
        (x - panel.x as f32) / layout.scale,
        (y - panel.y as f32) / layout.scale,
    )
}

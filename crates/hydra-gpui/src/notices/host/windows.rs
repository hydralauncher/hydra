use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME,
    QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState, SetWindowSubclass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    LWA_ALPHA, MA_NOACTIVATE, SM_XVIRTUALSCREEN, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    WM_MOUSEACTIVATE, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT, WS_POPUP,
    WS_THICKFRAME,
};

const SUBCLASS: usize = 0x4e4f_5449;

#[derive(Clone, Copy, PartialEq)]
pub struct Monitor {
    pub bounds: (i32, i32, i32, i32),
    pub work: (i32, i32, i32, i32),
    pub scale: f32,
}

fn rect(r: RECT) -> (i32, i32, i32, i32) {
    (r.left, r.top, r.right - r.left, r.bottom - r.top)
}

fn describe(monitor: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let (mut dpi_x, mut dpi_y) = (96, 96);
    unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    Some(Monitor {
        bounds: rect(info.rcMonitor),
        work: rect(info.rcWork),
        scale: dpi_x.max(96) as f32 / 96.0,
    })
}

pub fn handle(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

pub fn main_monitor(main: Option<isize>) -> Option<Monitor> {
    let shown = main.map(|h| h as HWND).filter(|&hwnd| unsafe {
        IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0
    });
    let monitor = match shown {
        Some(hwnd) => unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) },
        None => unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) },
    };
    describe(monitor)
}

pub fn foreground_monitor() -> Option<Monitor> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return main_monitor(None);
    }
    describe(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
}

pub fn fullscreen_app() -> bool {
    let mut state = 0;
    if unsafe { SHQueryUserNotificationState(&mut state) } >= 0
        && state == QUNS_RUNNING_D3D_FULL_SCREEN
    {
        return true;
    }
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return false;
    }
    let mut class = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
    if matches!(
        class.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow"
    ) {
        return false;
    }
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    if style & WS_CAPTION == WS_CAPTION && unsafe { IsZoomed(hwnd) } != 0 {
        return false;
    }
    let mut window = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut window) } == 0 {
        return false;
    }
    let Some(monitor) = describe(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
    else {
        return false;
    };
    let (x, y, width, height) = monitor.bounds;
    window.left <= x
        && window.top <= y
        && window.right >= x + width
        && window.bottom >= y + height
}

fn notification_state() -> i32 {
    let mut state = 0;
    if unsafe { SHQueryUserNotificationState(&mut state) } < 0 {
        return 0;
    }
    state
}

pub fn away() -> bool {
    matches!(
        notification_state(),
        QUNS_NOT_PRESENT | QUNS_PRESENTATION_MODE
    )
}

pub fn quiet() -> bool {
    use windows::UI::Notifications::{ToastNotificationManager, ToastNotificationMode};
    if notification_state() == QUNS_QUIET_TIME {
        return true;
    }
    ToastNotificationManager::GetDefault()
        .and_then(|manager| manager.NotificationMode())
        .is_ok_and(|mode| mode != ToastNotificationMode::Unrestricted)
}

unsafe extern "system" fn never_activate(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

pub fn prepare(window: isize, bounds: (i32, i32, i32, i32)) {
    crate::ui_thread::defer(move || {
        let hwnd = window as HWND;
        unsafe {
            if IsWindow(hwnd) == 0 {
                return;
            }
            SetWindowSubclass(hwnd, Some(never_activate), SUBCLASS, 0);
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                ex_style | (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) as isize,
            );
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY as u32,
                std::ptr::from_ref(&DWMNCRP_DISABLED).cast(),
                std::mem::size_of_val(&DWMNCRP_DISABLED) as u32,
            );
            let no_border: u32 = DWMWA_COLOR_NONE;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                (&raw const no_border).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let square = DWMWCP_DONOTROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const square).cast(),
                std::mem::size_of::<i32>() as u32,
            );
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_STYLE,
                (style & !((WS_CAPTION | WS_THICKFRAME) as isize)) | WS_POPUP as isize,
            );
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        set_bounds(window, bounds);
    });
}

pub fn set_bounds(window: isize, (x, y, width, height): (i32, i32, i32, i32)) {
    let hwnd = window as HWND;
    unsafe {
        if IsWindow(hwnd) != 0 {
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
        }
    }
}

pub fn set_click_through(window: isize, through: bool) {
    let hwnd = window as HWND;
    unsafe {
        if IsWindow(hwnd) == 0 {
            return;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let transparent = WS_EX_TRANSPARENT as isize;
        let next = if through {
            style | transparent
        } else {
            style & !transparent
        };
        if next != style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

pub fn cursor() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

pub fn desktop_left() -> i32 {
    unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) }
}

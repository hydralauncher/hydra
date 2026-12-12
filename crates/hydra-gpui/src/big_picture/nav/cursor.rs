use gpui::App;

#[cfg(windows)]
mod platform {
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui::App;
    use windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor;

    const SHOW: i32 = 1;
    const HIDE: i32 = 0;

    static HIDDEN: AtomicBool = AtomicBool::new(false);

    pub fn set_hidden(hidden: bool, _cx: &App) {
        if HIDDEN.swap(hidden, Ordering::Relaxed) != hidden {
            unsafe {
                ShowCursor(if hidden { HIDE } else { SHOW });
            }
        }
    }

    pub fn release() {
        if HIDDEN.swap(false, Ordering::Relaxed) {
            unsafe {
                ShowCursor(SHOW);
            }
        }
    }

    pub fn showing(_cx: &App) -> bool {
        unsafe {
            ShowCursor(SHOW);
            ShowCursor(HIDE) >= 0
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use gpui::App;

    pub fn set_hidden(hidden: bool, cx: &App) {
        if hidden && cx.is_cursor_visible() {
            cx.hide_cursor_until_mouse_moves();
        }
    }

    pub fn release() {}

    pub fn showing(cx: &App) -> bool {
        cx.is_cursor_visible()
    }
}

pub fn set_hidden(hidden: bool, cx: &App) {
    platform::set_hidden(hidden, cx);
}

pub fn release() {
    platform::release();
}

pub fn showing(cx: &App) -> bool {
    platform::showing(cx)
}

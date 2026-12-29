use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{AnyWindowHandle, App, AppContext, AsyncApp, Window};

use crate::ui_thread;

const FRESH: Duration = Duration::from_millis(500);
const REVEAL_POLL: Duration = Duration::from_millis(150);

struct Known {
    at: Instant,
    is_covered: bool,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<AnyWindowHandle, Known>> = RefCell::default();
}

pub fn is_covered(window: &Window) -> bool {
    let handle = window.window_handle();
    let known = WINDOWS.with_borrow(|windows| {
        windows
            .get(&handle)
            .filter(|known| known.is_covered || known.at.elapsed() < FRESH)
            .map(|known| known.is_covered)
    });
    if let Some(is_covered) = known {
        return is_covered;
    }
    let is_covered = platform::is_covered(window);
    remember(handle, is_covered);
    if is_covered {
        ui_thread::invoke(move |cx| {
            cx.spawn(async move |cx| refresh_when_revealed(handle, cx).await)
                .detach();
        });
    }
    is_covered
}

pub fn is_main_covered(cx: &mut App) -> bool {
    crate::shell::main_window(cx)
        .and_then(|handle| {
            cx.update_window(handle, |_, window, _| is_covered(window))
                .ok()
        })
        .unwrap_or(false)
}

fn remember(handle: AnyWindowHandle, is_covered: bool) {
    let known = Known {
        at: Instant::now(),
        is_covered,
    };
    WINDOWS.with_borrow_mut(|windows| windows.insert(handle, known));
}

async fn refresh_when_revealed(handle: AnyWindowHandle, cx: &mut AsyncApp) {
    loop {
        cx.background_executor().timer(REVEAL_POLL).await;
        let is_covered = cx.update_window(handle, |_, window, _| {
            let is_covered = platform::is_covered(window);
            if !is_covered {
                remember(handle, false);
                window.refresh();
            }
            is_covered
        });
        match is_covered {
            Ok(true) => {}
            Ok(false) => return,
            Err(_) => {
                WINDOWS.with_borrow_mut(|windows| windows.remove(&handle));
                return;
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn is_covered(_: &gpui::Window) -> bool {
        false
    }
}

#[cfg(windows)]
mod platform {
    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetWindowRgn, RGN_ERROR};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, IsIconic, IsWindowVisible,
        WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TRANSPARENT,
    };

    const MAX_WINDOWS: usize = 512;
    const MAX_PIECES: usize = 64;

    pub fn is_covered(window: &Window) -> bool {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return false;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return false;
        };
        let hwnd = win32.hwnd.get() as HWND;
        if unsafe { IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 } {
            return false;
        }
        let Some(frame) = frame_of(hwnd) else {
            return false;
        };
        let mut uncovered = vec![frame];
        let mut above = hwnd;
        for _ in 0..MAX_WINDOWS {
            above = unsafe { GetWindow(above, GW_HWNDPREV) };
            if above.is_null() {
                return false;
            }
            if !is_opaque(above) {
                continue;
            }
            let Some(cover) = frame_of(above) else {
                continue;
            };
            uncovered = uncovered
                .iter()
                .flat_map(|piece| without(piece, &cover))
                .collect();
            if uncovered.is_empty() {
                return true;
            }
            if uncovered.len() > MAX_PIECES {
                return false;
            }
        }
        false
    }

    fn is_opaque(hwnd: HWND) -> bool {
        if unsafe { IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 } {
            return false;
        }
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        if style & (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP) != 0 {
            return false;
        }
        attribute::<u32>(hwnd, DWMWA_CLOAKED as u32) == Some(0) && !has_region(hwnd)
    }

    fn has_region(hwnd: HWND) -> bool {
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            let kind = GetWindowRgn(hwnd, region);
            DeleteObject(region);
            kind != RGN_ERROR
        }
    }

    fn frame_of(hwnd: HWND) -> Option<RECT> {
        attribute::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32)
            .filter(|frame| frame.right > frame.left && frame.bottom > frame.top)
    }

    fn attribute<T: Default>(hwnd: HWND, attribute: u32) -> Option<T> {
        let mut value = T::default();
        let result = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                attribute,
                (&raw mut value).cast(),
                size_of::<T>() as u32,
            )
        };
        (result >= 0).then_some(value)
    }

    fn without(piece: &RECT, cover: &RECT) -> Vec<RECT> {
        let top = piece.top.max(cover.top);
        let bottom = piece.bottom.min(cover.bottom);
        let left = piece.left.max(cover.left);
        let right = piece.right.min(cover.right);
        if top >= bottom || left >= right {
            return vec![*piece];
        }
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        [
            rect(piece.left, piece.top, piece.right, top),
            rect(piece.left, bottom, piece.right, piece.bottom),
            rect(piece.left, top, left, bottom),
            rect(right, top, piece.right, bottom),
        ]
        .into_iter()
        .filter(|rest| rest.left < rest.right && rest.top < rest.bottom)
        .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
            RECT {
                left,
                top,
                right,
                bottom,
            }
        }

        fn area_left(covers: &[RECT]) -> i32 {
            let mut pieces = vec![rect(0, 0, 100, 100)];
            for cover in covers {
                pieces = pieces
                    .iter()
                    .flat_map(|piece| without(piece, cover))
                    .collect();
            }
            pieces
                .iter()
                .map(|piece| (piece.right - piece.left) * (piece.bottom - piece.top))
                .sum()
        }

        #[test]
        fn covers_are_taken_away() {
            assert_eq!(area_left(&[]), 10_000);
            assert_eq!(area_left(&[rect(100, 0, 200, 100)]), 10_000);
            assert_eq!(area_left(&[rect(40, 40, 60, 60)]), 9_600);
            assert_eq!(area_left(&[rect(0, 0, 50, 100), rect(50, 0, 100, 99)]), 50);
            assert_eq!(
                area_left(&[rect(-5, -5, 50, 120), rect(40, -5, 200, 120)]),
                0
            );
        }
    }
}

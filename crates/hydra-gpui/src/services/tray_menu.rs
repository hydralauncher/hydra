//! The tray icon's menu on Windows: a small window of its own at the pointer,
//! drawn with the menu surface (components/menu_surface.rs) like every menu
//! in the app. "Recent games" heads the recently played games with their
//! icons, then Open Hydra and Quit. Win32's own popup menu can't draw the
//! surface's 32px rows, rounded highlights or the app's dark look.
//!
//! The window is the menu's box: opaque and square, Windows 11 rounding its
//! corners and drawing its border in the box's color along that curve (a
//! border of our own, rounded inside the window's clip, left light slivers
//! in the corners; Windows 10, which rounds nothing, gets ours). It opens above the
//! pointer (below it when the taskbar is at the top), inside the display's
//! work area.
//!
//! It never takes the focus (WS_EX_NOACTIVATE): the hidden icons flyout the
//! icon may sit in closes once it loses the focus and the pointer leaves it,
//! and Windows' own tray menus leave it open. So it closes on a press
//! anywhere outside it, which a low-level mouse hook sees while it is open,
//! or after a row runs; the pointer highlights the rows.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};

use gpui::{
    App, Bounds, Context, DisplayId, IntoElement, ParentElement, Pixels, Point, Render,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, Window, WindowHandle, point,
    prelude::*, px, size,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};

use crate::app::tr;
use crate::components::menu_surface::{
    self, ICON_SIZE, INSET, Lead, Origin, ROW_GAP, ROW_HEIGHT, ROW_PADDING, Row, SEPARATOR_HEIGHT,
};
use crate::services::tray::{self, Action};
use crate::theme;

/// A recently played game in the menu.
#[derive(Clone)]
pub struct MenuGame {
    pub label: SharedString,
    pub executable: String,
    pub icon: Option<Arc<RenderImage>>,
}

/// The box's border, white 10% over FILL, as a COLORREF (0x00BBGGRR) for
/// Windows to draw.
const BORDER_COLORREF: u32 = 0x002c_2a2a;
/// The heading: `section_label`'s 8px, 16px line and 4px.
const HEADING_HEIGHT: f32 = 28.0;
const MIN_WIDTH: f32 = 200.0;
const MAX_WIDTH: f32 = 320.0;
/// About a 13px Noto Sans character, to size the box for its longest label.
const CHAR_WIDTH: f32 = 7.2;
/// The box's border, on each side (Windows draws it on Windows 11).
const BORDER_WIDTH: f32 = 1.0;
/// Windows' DPI at 100% scaling: a monitor's DPI over it is its scale.
const DEFAULT_DPI: u32 = 96;
/// The surface's #121214, opaque: nothing of the app is behind this window.
const FILL: u32 = 0x121214;

thread_local! {
    static OPEN: RefCell<Option<WindowHandle<TrayMenu>>> = const { RefCell::new(None) };
}

/// The mouse hook while the menu is open, and the menu's window.
static HOOK: AtomicIsize = AtomicIsize::new(0);
static POPUP: AtomicIsize = AtomicIsize::new(0);

pub struct TrayMenu {
    games: Vec<MenuGame>,
    open_label: SharedString,
    quit_label: SharedString,
    closed: bool,
    /// Windows draws the border (Windows 11); else the box draws its own.
    system_border: bool,
}

/// Where the window goes: its origin (logical pixels on `display`).
struct Placement {
    origin: Point<Pixels>,
    display: Option<DisplayId>,
}

/// Opens the menu at `at` (the pointer, in physical screen pixels), in
/// place of one already open.
pub fn show(at: (f64, f64), games: Vec<MenuGame>, cx: &mut App) {
    close_open(cx);
    let open_label = tr("system_tray.open");
    let quit_label = tr("system_tray.quit");
    let (width, height) = box_size(&games, &[&open_label, &quit_label]);
    let Some(place) = placement(at, width, height, cx) else {
        return;
    };
    let options = gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::new(
            place.origin,
            size(px(width), px(height)),
        ))),
        titlebar: None,
        focus: false,
        show: true,
        kind: gpui::WindowKind::PopUp,
        // never active: hovers redraw at the display's rate
        inactive_frame_interval: None,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: place.display,
        keep_given_bounds: true,
        ..Default::default()
    };
    let result = cx.open_window(options, move |window, cx| {
        let system_border = match hwnd(window) {
            Some(hwnd) => {
                no_activate(hwnd);
                let system_border = round_corners(hwnd);
                hook_clicks(hwnd);
                system_border
            }
            None => false,
        };
        cx.new(|_| TrayMenu {
            games,
            open_label,
            quit_label,
            closed: false,
            system_border,
        })
    });
    match result {
        Ok(handle) => OPEN.with(|o| *o.borrow_mut() = Some(handle)),
        Err(error) => {
            unhook_clicks();
            log::error!("Failed to open the tray menu: {error}");
        }
    }
}

/// A game icon that loaded after the menu opened: the games running
/// `executables` show it.
pub fn set_icon(executables: &[String], icon: Arc<RenderImage>, cx: &mut App) {
    let Some(open) = OPEN.with(|o| *o.borrow()) else {
        return;
    };
    let _ = open.update(cx, |menu, _, cx| {
        for game in &mut menu.games {
            if executables.contains(&game.executable) {
                game.icon = Some(icon.clone());
            }
        }
        cx.notify();
    });
}

/// Closes the open menu, if any.
fn close_open(cx: &mut App) {
    if let Some(open) = OPEN.with(|o| o.borrow_mut().take()) {
        let _ = open.update(cx, |menu, window, _| menu.close(window));
    }
    unhook_clicks();
}

/// The box's size: the heading and the games (when there are any), Open,
/// Quit and the separators between, as wide as the longest label needs.
fn box_size(games: &[MenuGame], labels: &[&SharedString]) -> (f32, f32) {
    let games_height = if games.is_empty() {
        0.0
    } else {
        HEADING_HEIGHT + games.len() as f32 * ROW_HEIGHT + SEPARATOR_HEIGHT
    };
    // the border (Windows' or the box's), the inset, then Open, a separator
    // and Quit
    let height =
        2.0 * BORDER_WIDTH + 2.0 * INSET + games_height + 2.0 * ROW_HEIGHT + SEPARATOR_HEIGHT;
    let longest = games
        .iter()
        .map(|g| &g.label)
        .chain(labels.iter().copied())
        .map(|label| label.chars().count())
        .max()
        .unwrap_or(0) as f32;
    let width = 2.0 * BORDER_WIDTH
        + 2.0 * INSET
        + 2.0 * ROW_PADDING
        + ICON_SIZE
        + ROW_GAP
        + longest * CHAR_WIDTH;
    (width.clamp(MIN_WIDTH, MAX_WIDTH).round(), height)
}

/// The box's corner at the pointer: its bottom-left (its top-left when there
/// is no room above), moved left when it would leave the work area. GPUI
/// takes a display's logical pixels as its physical ones over its scale.
fn placement(at: (f64, f64), width: f32, height: f32, cx: &App) -> Option<Placement> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    let pointer = POINT {
        x: at.0.round() as i32,
        y: at.1.round() as i32,
    };
    // SAFETY: plain Win32 queries on a monitor handle from MonitorFromPoint;
    // MONITORINFO carries its size and the DPI out-pointers are locals.
    let (work, scale) = unsafe {
        let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let (mut dpi_x, mut dpi_y) = (DEFAULT_DPI, DEFAULT_DPI);
        let scale = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0 {
            dpi_x as f32 / DEFAULT_DPI as f32
        } else {
            1.0
        };
        (info.rcWork, scale)
    };
    let logical = |v: i32| v as f32 / scale;
    let (x, y) = (logical(pointer.x), logical(pointer.y));
    let (left, top, right, bottom) = (
        logical(work.left),
        logical(work.top),
        logical(work.right),
        logical(work.bottom),
    );
    let box_x = if x + width <= right {
        x
    } else {
        (x - width).max(left)
    };
    // the pointer is on the taskbar: the box sits on the work area's edge
    let anchor_y = y.clamp(top, bottom);
    let box_y = if anchor_y - height >= top {
        anchor_y - height
    } else {
        anchor_y.min(bottom - height).max(top)
    };
    let display = cx
        .displays()
        .into_iter()
        .find(|d| d.bounds().contains(&point(px(x), px(y))))
        .map(|d| d.id());
    Some(Placement {
        origin: point(px(box_x.round()), px(box_y.round())),
        display,
    })
}

fn hwnd(window: &Window) -> Option<HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as HWND),
        _ => None,
    }
}

/// A press on the window doesn't make it the active one.
fn no_activate(hwnd: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_NOACTIVATE,
    };
    // SAFETY: the window is ours and alive for the call.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE as isize);
    }
}

/// Windows 11 rounds the window's corners and draws its border in the box's
/// color. False when Windows can't draw the border (Windows 10).
fn round_corners(hwnd: HWND) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    // SAFETY: the window is ours and alive; each attribute is a u32 read
    // from a local for the call. Windows 10 refuses both.
    unsafe {
        let corners = DWMWCP_ROUND as u32;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corners).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let border = BORDER_COLORREF;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&raw const border).cast(),
            std::mem::size_of::<u32>() as u32,
        ) == 0
    }
}

/// Watches every press on the desktop while the menu is open: one outside
/// it closes the menu.
fn hook_clicks(popup: HWND) {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_MOUSE_LL};
    POPUP.store(popup as isize, Ordering::Relaxed);
    if HOOK.load(Ordering::Relaxed) != 0 {
        return;
    }
    // SAFETY: a low-level hook runs on this (the UI) thread, whose message
    // loop the app pumps; `mouse_hook` only reads its arguments and queues
    // the close.
    let hook = unsafe {
        SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(mouse_hook),
            GetModuleHandleW(std::ptr::null()),
            0,
        )
    };
    if hook.is_null() {
        log::warn!("tray menu: no mouse hook; it closes only when a row runs");
    }
    HOOK.store(hook as isize, Ordering::Relaxed);
}

fn unhook_clicks() {
    use windows_sys::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx;
    POPUP.store(0, Ordering::Relaxed);
    let hook = HOOK.swap(0, Ordering::Relaxed);
    if hook != 0 {
        // SAFETY: the hook this module installed, removed once.
        unsafe { UnhookWindowsHookEx(hook as _) };
    }
}

/// The low-level mouse hook: a button pressed outside the menu's window
/// closes it (from the app's queue, not inside the hook).
unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows_sys::Win32::Graphics::Gdi::PtInRect;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetWindowRect, HC_ACTION, MSLLHOOKSTRUCT, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
        WM_RBUTTONDOWN, WM_XBUTTONDOWN,
    };
    if code == HC_ACTION as i32
        && matches!(
            wparam as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        let popup = POPUP.load(Ordering::Relaxed) as HWND;
        // SAFETY: for a mouse message, `lparam` points to the hook's
        // MSLLHOOKSTRUCT; the window rect is a local.
        let outside = unsafe {
            let info = &*(lparam as *const MSLLHOOKSTRUCT);
            let mut rect: RECT = std::mem::zeroed();
            !popup.is_null()
                && GetWindowRect(popup, &mut rect) != 0
                && PtInRect(&rect, info.pt) == 0
        };
        if outside {
            crate::ui_thread::invoke(close_open);
        }
    }
    // SAFETY: passing the event on, as every hook must.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

impl TrayMenu {
    fn close(&mut self, window: &mut Window) {
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        unhook_clicks();
        window.remove_window();
    }

    /// Runs row `index` (a game, Open or Quit) and closes the menu.
    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        let action = match self.games.get(index) {
            Some(game) => Action::Game(game.executable.clone()),
            None if index == self.games.len() => Action::Open,
            None => Action::Quit,
        };
        self.close(window);
        cx.defer(move |cx| tray::run(action, cx));
    }

    /// Row `index`, highlighted under the pointer.
    fn row(&self, index: usize, row: Row, cx: &mut Context<Self>) -> impl IntoElement {
        menu_surface::row(SharedString::from(format!("tray-menu-row-{index}")), row)
            .on_click(cx.listener(move |menu, _, window, cx| menu.activate(index, window, cx)))
    }
}

impl Render for TrayMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the whole window, square (Windows rounds it), no shadow or blur
        let mut menu = menu_surface::surface("tray-menu", 1.0, false, Origin { x: 0.0, y: 0.0 })
            .size_full()
            .rounded(px(0.))
            .bg(theme::hex(FILL))
            .backdrop_blur(px(0.))
            .shadow(Vec::new())
            // Windows draws its border over the window's edge: the box's
            // own stays there, transparent, so the rows don't move
            .when(self.system_border, |d| {
                d.border_color(gpui::transparent_black())
            });
        if !self.games.is_empty() {
            // in line with the games' names, past their icons
            menu = menu.child(
                menu_surface::section_label(tr("system_tray.recent_games"))
                    .pl(px(ROW_PADDING + ICON_SIZE + ROW_GAP)),
            );
            let games = self.games.clone();
            for (index, game) in games.into_iter().enumerate() {
                let lead = match game.icon {
                    Some(icon) => Lead::Image(icon),
                    None => Lead::Blank,
                };
                menu = menu.child(self.row(index, Row::new(game.label).lead(lead), cx));
            }
            menu = menu.child(menu_surface::separator());
        }
        let open = self.games.len();
        menu.child(self.row(
            open,
            Row::new(self.open_label.clone()).lead(Lead::Blank),
            cx,
        ))
        .child(menu_surface::separator())
        .child(self.row(
            open + 1,
            Row::new(self.quit_label.clone()).lead(Lead::Blank),
            cx,
        ))
        .map(theme::root_font)
    }
}

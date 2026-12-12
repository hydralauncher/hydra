//! The total of unread chat messages on the taskbar button or the launcher.
//!
//! - Windows has no numeric badge: the count is drawn into a 32px overlay
//!   icon (an error-red disc, the white 700 label, "9+" past nine) and set
//!   on every visible window through
//!   ITaskbarList3::SetOverlayIcon, with "N new messages" as its text.
//!   Overlays are lost when a window hides, so `reapply` runs when one
//!   shows again.
//! - Linux: the Unity launcher API, the
//!   `com.canonical.Unity.LauncherEntry.Update` signal for
//!   `application://hydra-neo.desktop` (docks such as Dash to Dock and
//!   Plank show it).
//! - macOS: the dock tile's badge label (not done here: no AppKit bindings
//!   in this crate).

use std::cell::Cell;

use gpui::App;

/// Twice the 16px overlay slot.
pub const SIZE: u32 = 32;
const MAX_LABELLED_COUNT: u32 = 9;

thread_local! {
    static COUNT: Cell<u32> = const { Cell::new(0) };
    /// The main window's progress bar (0..1), none when cleared.
    static PROGRESS: Cell<Option<f64>> = const { Cell::new(None) };
}

/// The taskbar progress of the active download (a finished download, 1,
/// clears it). Windows: ITaskbarList3 SetProgressState/SetProgressValue on
/// the main window; Linux: the Unity launcher's `progress`. Sent per whole
/// percent.
pub fn set_progress(progress: Option<f64>, cx: &mut App) {
    let progress = progress.filter(|p| p.is_finite() && *p >= 0.0 && *p < 1.0);
    let previous = PROGRESS.with(|c| c.replace(progress));
    let step = |p: Option<f64>| p.map(|p| (p * 100.0) as i64);
    if step(previous) == step(progress) && previous.is_some() == progress.is_some() {
        return;
    }
    apply_progress(progress, cx);
}

#[cfg(target_os = "linux")]
fn apply_progress(progress: Option<f64>, _cx: &mut App) {
    std::thread::spawn(move || {
        if let Err(error) = linux::progress(progress) {
            log::warn!("Failed to update the launcher progress: {error}");
        }
    });
}

#[cfg(windows)]
fn apply_progress(progress: Option<f64>, cx: &mut App) {
    let Some(main) = crate::shell::main_window(cx) else {
        return;
    };
    let _ = main.update(cx, |_, window, _| {
        if let Some(hwnd) = windows::hwnd(window) {
            windows::set_progress(hwnd, progress);
        }
    });
}

#[cfg(not(any(windows, target_os = "linux")))]
fn apply_progress(_progress: Option<f64>, _cx: &mut App) {}

/// The badge's label: none at 0, "9+" past nine.
pub fn label(count: u32) -> Option<String> {
    match count {
        0 => None,
        c if c > MAX_LABELLED_COUNT => Some(format!("{MAX_LABELLED_COUNT}+")),
        c => Some(c.to_string()),
    }
}

/// The badge as straight (not premultiplied) RGBA, SIZE square, with the
/// app's Noto Sans Bold for the label.
pub fn render(label: &str) -> Option<Vec<u8>> {
    let center = SIZE as f32 / 2.0;
    let font_size = if label.chars().count() > 1 { 16 } else { 20 };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}">
<circle cx="{center}" cy="{center}" r="{center}" fill="#e11d48"/>
<text x="{center}" y="{center}" dy="0.35em" text-anchor="middle" font-family="Noto Sans" font-weight="700" font-size="{font_size}" fill="#ffffff">{label}</text>
</svg>"##
    );
    let mut options = resvg::usvg::Options::default();
    {
        let db = options.fontdb_mut();
        for font in crate::assets::FONTS {
            db.load_font_data(font.to_vec());
        }
        db.set_sans_serif_family("Noto Sans");
    }
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &options).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(SIZE, SIZE)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    Some(
        pixmap
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}

/// The unread count (applied only when it changed).
pub fn set_count(count: u32, cx: &mut App) {
    if COUNT.with(|c| c.replace(count)) == count {
        return;
    }
    apply(count, cx);
}

/// Put the overlay back on every visible window (a window showed again).
pub fn reapply(cx: &mut App) {
    let count = COUNT.with(Cell::get);
    if count > 0 {
        apply(count, cx);
    }
    if let Some(progress) = PROGRESS.with(Cell::get) {
        apply_progress(Some(progress), cx);
    }
}

#[cfg(target_os = "linux")]
fn apply(count: u32, _cx: &mut App) {
    std::thread::spawn(move || {
        if let Err(error) = linux::update(count) {
            log::warn!("Failed to update the launcher badge: {error}");
        }
    });
}

#[cfg(windows)]
fn apply(count: u32, cx: &mut App) {
    let description = if count > 0 {
        crate::app::tr_count(
            "notifications.chat_unread_summary_title",
            count as f64,
            &[("count", count.to_string().into())],
        )
        .to_string()
    } else {
        String::new()
    };
    let icon = label(count).and_then(|l| windows::overlay(&l));
    if count > 0 && icon.is_none() {
        log::error!("Failed to update chat taskbar badge: no overlay icon");
        return;
    }
    for handle in cx.windows() {
        let _ = handle.update(cx, |_, window, _| {
            if let Some(hwnd) = windows::hwnd(window) {
                windows::set_overlay(hwnd, icon.unwrap_or(0), &description);
            }
        });
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn apply(_count: u32, _cx: &mut App) {}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;

    use zbus::zvariant::Value;

    /// The app's desktop entry (tools/package/package-linux.sh).
    const APP_URI: &str = "application://hydra-neo.desktop";

    pub fn update(count: u32) -> zbus::Result<()> {
        let connection = zbus::blocking::Connection::session()?;
        let mut properties: HashMap<&str, Value> = HashMap::new();
        properties.insert("count", Value::I64(count as i64));
        properties.insert("count-visible", Value::Bool(count > 0));
        connection.emit_signal(
            None::<&str>,
            "/com/canonical/unity/launcherentry/hydralauncher",
            "com.canonical.Unity.LauncherEntry",
            "Update",
            &(APP_URI, properties),
        )
    }

    /// The launcher entry's progress bar (`None` hides it).
    pub fn progress(progress: Option<f64>) -> zbus::Result<()> {
        let connection = zbus::blocking::Connection::session()?;
        let mut properties: HashMap<&str, Value> = HashMap::new();
        properties.insert("progress", Value::F64(progress.unwrap_or(0.0)));
        properties.insert("progress-visible", Value::Bool(progress.is_some()));
        connection.emit_signal(
            None::<&str>,
            "/com/canonical/unity/launcherentry/hydralauncher",
            "com.canonical.Unity.LauncherEntry",
            "Update",
            &(APP_URI, properties),
        )
    }
}

#[cfg(windows)]
mod windows {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::c_void;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows_sys::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, HICON, ICONINFO, IsWindowVisible,
    };
    use windows_sys::core::GUID;

    /// CLSID_TaskbarList
    const CLSID_TASKBAR_LIST: GUID = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
    /// IID_ITaskbarList3
    const IID_ITASKBAR_LIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);

    /// ITaskbarList3's vtable up to SetOverlayIcon (IUnknown, ITaskbarList,
    /// ITaskbarList2, then ITaskbarList3 in declaration order).
    #[repr(C)]
    struct Vtbl {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        hr_init: unsafe extern "system" fn(*mut c_void) -> i32,
        add_tab: usize,
        delete_tab: usize,
        activate_tab: usize,
        set_active_alt: usize,
        mark_fullscreen_window: usize,
        set_progress_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> i32,
        set_progress_state: unsafe extern "system" fn(*mut c_void, HWND, i32) -> i32,
        register_tab: usize,
        unregister_tab: usize,
        set_tab_order: usize,
        set_tab_active: usize,
        thumb_bar_add_buttons: usize,
        thumb_bar_update_buttons: usize,
        thumb_bar_set_image_list: usize,
        set_overlay_icon: unsafe extern "system" fn(*mut c_void, HWND, HICON, *const u16) -> i32,
    }

    thread_local! {
        static TASKBAR: RefCell<Option<*mut c_void>> = const { RefCell::new(None) };
        /// the overlays drawn so far, by label
        static ICONS: RefCell<HashMap<String, isize>> = RefCell::new(HashMap::new());
    }

    fn taskbar() -> Option<*mut c_void> {
        TASKBAR.with(|t| {
            if let Some(p) = *t.borrow() {
                return Some(p);
            }
            // SAFETY: plain COM calls on the UI thread; the pointer comes from
            // CoCreateInstance and is only used through its vtable.
            unsafe {
                CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
                let mut p: *mut c_void = std::ptr::null_mut();
                let hr = CoCreateInstance(
                    &CLSID_TASKBAR_LIST,
                    std::ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_ITASKBAR_LIST3,
                    &mut p,
                );
                if hr < 0 || p.is_null() {
                    log::error!("Failed to create the taskbar list: {hr:#x}");
                    return None;
                }
                let vtbl = *(p as *const *const Vtbl);
                if ((*vtbl).hr_init)(p) < 0 {
                    ((*vtbl).release)(p);
                    return None;
                }
                *t.borrow_mut() = Some(p);
                Some(p)
            }
        })
    }

    /// The overlay icon for `label` (made once).
    pub fn overlay(label: &str) -> Option<isize> {
        if let Some(icon) = ICONS.with(|i| i.borrow().get(label).copied()) {
            return Some(icon);
        }
        let rgba = super::render(label)?;
        // BGRA, top-down rows (CreateBitmap's layout)
        let bgra: Vec<u8> = rgba
            .chunks_exact(4)
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
        let size = super::SIZE as i32;
        // SAFETY: the bitmaps are made from buffers of the right size and
        // deleted once the icon has copied them.
        let icon = unsafe {
            let color = CreateBitmap(size, size, 1, 32, bgra.as_ptr() as *const c_void);
            let mask_bits = vec![0u8; (super::SIZE * super::SIZE / 8) as usize];
            let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as *const c_void);
            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask,
                hbmColor: color,
            };
            let icon = CreateIconIndirect(&info);
            DeleteObject(color);
            DeleteObject(mask);
            icon
        };
        if icon.is_null() {
            return None;
        }
        let icon = icon as isize;
        ICONS.with(|i| i.borrow_mut().insert(label.to_string(), icon));
        Some(icon)
    }

    pub fn hwnd(window: &gpui::Window) -> Option<isize> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }

    /// TBPF_NOPROGRESS / TBPF_NORMAL
    const NO_PROGRESS: i32 = 0;
    const NORMAL: i32 = 2;

    /// The normal state with the value out of 100, or no progress.
    pub fn set_progress(hwnd: isize, progress: Option<f64>) {
        let hwnd = hwnd as HWND;
        // SAFETY: a live top-level window of ours; the taskbar list is a
        // valid ITaskbarList3 (see `taskbar`).
        unsafe {
            let Some(p) = taskbar() else { return };
            let vtbl = *(p as *const *const Vtbl);
            let hr = match progress {
                Some(value) => {
                    ((*vtbl).set_progress_state)(p, hwnd, NORMAL);
                    ((*vtbl).set_progress_value)(p, hwnd, (value * 100.0).round() as u64, 100)
                }
                None => ((*vtbl).set_progress_state)(p, hwnd, NO_PROGRESS),
            };
            if hr < 0 {
                log::error!("Failed to set the taskbar progress: {hr:#x}");
            }
        }
    }

    /// The overlay icon and its description on a visible window (`icon` 0
    /// clears it).
    pub fn set_overlay(hwnd: isize, icon: isize, description: &str) {
        let hwnd = hwnd as HWND;
        // SAFETY: a live top-level window of ours; the taskbar list is a
        // valid ITaskbarList3 (see `taskbar`).
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return;
            }
            let Some(p) = taskbar() else { return };
            let text: Vec<u16> = description.encode_utf16().chain([0]).collect();
            let vtbl = *(p as *const *const Vtbl);
            let hr = ((*vtbl).set_overlay_icon)(p, hwnd, icon as HICON, text.as_ptr());
            if hr < 0 {
                log::error!("Failed to update chat taskbar badge: {hr:#x}");
            }
        }
    }
}

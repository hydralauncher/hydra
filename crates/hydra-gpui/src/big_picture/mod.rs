//! Big Picture: the controller-first mode, in a window of its own.
//!
//! A frameless fullscreen window with background #0a0a0a on the main
//! window's display. The main window is hidden while it is open and comes
//! back when it closes. It opens from `--big-picture`, the
//! `launchInBigPicture` preference and the title bar's button, on `/library`
//! or `/` (`bigPictureLaunchToLibraryPage`, else `launchToLibraryPage`).
//!
//! Modules: `app.rs` is the root, `router.rs` the routes and the history,
//! `theme.rs` the tokens, `nav/` the focus and navigation system, `layout/`
//! the sidebar and header, `components/` the shared widgets (one file each),
//! `modals/` the shared modals, `pages/` the pages, `dev.rs` the test hooks
//! (fixed size, scripted input, screenshots).

pub mod app;
pub mod classics_launch;
pub mod components;
pub mod dev;
pub mod drift;
pub mod images;
pub mod layout;
pub mod library;
pub mod modals;
pub mod motion;
pub mod nav;
pub mod pages;
pub mod prompts;
pub mod router;
pub mod theme;

use std::cell::RefCell;

use gpui::{
    App, AppContext, Bounds, Entity, TitlebarOptions, WindowBounds, WindowOptions, point, px, size,
};

use crate::services::prefs;

const HIDE_TIME: std::time::Duration = std::time::Duration::from_millis(100);

/// The open window and its root.
#[derive(Clone)]
struct Open {
    window: gpui::AnyWindowHandle,
    root: Entity<app::BigPicture>,
    /// The main window was on screen (or the app started in Big Picture):
    /// it comes back when this window closes.
    restore_main: bool,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    /// Big Picture's downloads store: fed by every download packet, kept
    /// while the app runs.
    static DOWNLOADS: RefCell<hydra_bp_data::downloads::DownloadsStore> =
        RefCell::new(Default::default());
    /// The store hears the packets: the downloads page turns it on the
    /// first time it shows.
    static DOWNLOADS_LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// From the downloads page's first show on, the store hears the packets.
pub fn init_downloads_store() {
    DOWNLOADS_LISTENING.with(|l| l.set(true));
}

/// The download service's progress packet, for Big Picture's store (the
/// speed history and the peak per game).
pub fn on_download_progress(packet: Option<&hydra_downloads::manager::Progress>) {
    if !DOWNLOADS_LISTENING.with(|l| l.get()) {
        return;
    }
    DOWNLOADS.with(|store| {
        store
            .borrow_mut()
            .set_last_packet(packet.map(hydra_bp_data::downloads::ProgressPacket::from))
    });
}

/// Reads Big Picture's downloads store.
pub fn with_downloads_store<R>(
    f: impl FnOnce(&hydra_bp_data::downloads::DownloadsStore) -> R,
) -> R {
    DOWNLOADS.with(|store| f(&store.borrow()))
}

/// Whether the Big Picture window is open.
pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

/// The Big Picture window while it is open.
pub fn window() -> Option<gpui::AnyWindowHandle> {
    OPEN.with(|o| o.borrow().as_ref().map(|open| open.window))
}

/// The root view while the window is open.
pub fn root() -> Option<Entity<app::BigPicture>> {
    OPEN.with(|o| o.borrow().as_ref().map(|open| open.root.clone()))
}

/// Big Picture opens at startup: `--big-picture` or the
/// `launchInBigPicture` preference.
pub fn launches_at_startup(args: &crate::Args) -> bool {
    args.big_picture || prefs::flag(&prefs::get(), "launchInBigPicture")
}

/// The first path, `/library` or `/`: `bigPictureLaunchToLibraryPage`
/// decides when it is set, else `launchToLibraryPage`.
fn start_path() -> String {
    if let Some(path) = dev::start_path() {
        return path;
    }
    let preferences = prefs::get();
    let library = match preferences
        .get("bigPictureLaunchToLibraryPage")
        .filter(|value| !value.is_null())
    {
        // only a missing or null value falls back; any stored value decides
        Some(value) => js_truthy(value),
        None => preferences
            .get("launchToLibraryPage")
            .is_some_and(js_truthy),
    };
    if library { "/library" } else { "/" }.into()
}

fn js_truthy(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        serde_json::Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Opens Big Picture at startup: the main window was never shown and
/// appears when Big Picture closes.
pub fn open_at_startup(cx: &mut App) {
    open_with(true, cx);
}

/// Focuses the open window, or opens one over the main window's display
/// and hides the main window.
pub fn open(cx: &mut App) {
    cx.defer(|cx| open_with(false, cx));
}

fn open_with(startup: bool, cx: &mut App) {
    if let Some(open) = OPEN.with(|o| o.borrow().clone()) {
        if open
            .window
            .update(cx, |_, window, _| window.activate())
            .is_ok()
        {
            return;
        }
        OPEN.with(|o| o.borrow_mut().take());
    }
    let main = crate::shell::main_window(cx);
    // the main window's display, else the primary
    let display = main
        .and_then(|handle| handle.update(cx, |_, window, cx| window.display(cx)).ok())
        .flatten()
        .or_else(|| cx.primary_display());
    let display_bounds = display
        .as_ref()
        .map(|d| d.bounds())
        .unwrap_or_else(|| Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.))));
    let fixed = dev::fixed_size();
    let hidden = dev::hidden();
    let defer_fullscreen_show = cfg!(windows) && fixed.is_none();
    let window_bounds = match fixed {
        Some((w, h)) => {
            // the background test window sits just left of the desktop:
            // never on the user's screen, never under the user's pointer (a
            // pointer over it is mouse mode) (on a private Xvfb,
            // `HYDRA_BP_ONSCREEN=1` keeps it at the origin so it can be
            // captured)
            let origin = if hidden && !dev::onscreen_test_window() {
                point(
                    display_bounds.origin.x - px(w + 100.),
                    display_bounds.origin.y,
                )
            } else {
                display_bounds.origin
            };
            WindowBounds::Windowed(Bounds::new(origin, size(px(w), px(h))))
        }
        None => WindowBounds::Fullscreen(display_bounds),
    };
    let mut options = WindowOptions::new()
        .window_bounds(Some(window_bounds))
        // frameless
        .titlebar(Some(TitlebarOptions {
            title: Some("Hydra Big Picture".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }))
        .display_id(display.as_ref().map(|d| d.id()))
        .is_resizable(fixed.is_none())
        .inactive_frame_interval(None);
    // the background test window shows without taking the focus
    options.show = !defer_fullscreen_show;
    options.focus = !hidden;
    // created off the desktop at its size: it never flashes on the user's
    // screen (GPUI would otherwise open it centred at its default bounds)
    options.keep_given_bounds = hidden && fixed.is_some();
    if !cfg!(windows) {
        options.window_decorations = Some(gpui::WindowDecorations::Client);
        options.app_id = Some(crate::services::taskbar_identity::APP_ID.into());
    }
    let path = start_path();
    let result = crate::services::taskbar_identity::open_window(cx, options, move |window, cx| {
        if let Some((w, h)) = fixed {
            // a hidden Windows window keeps no size until it is resized
            window.resize(size(px(w), px(h)));
        }
        // pixel snapping that rounds 0.5 up
        window.set_chromium_pixel_snapping(true);
        // Text antialiasing per surface: LCD on an opaque background of its layer,
        // grayscale elsewhere (the main window stays grayscale). HYDRA_BP_LCD=0 turns it
        // off.
        window.set_chromium_lcd_text(std::env::var("HYDRA_BP_LCD").as_deref() != Ok("0"));
        // Grayscale glyphs on DirectWrite: the mask from the ClearType texture's
        // luminance, preblended for the text colour (contrast and gamma fitted on the
        // toasts). HYDRA_BP_GRAY_TEXT=0 turns it off; HYDRA_BP_TEXT_GAMMA /
        // HYDRA_BP_TEXT_CONTRAST override the preblend's values.
        window
            .set_chromium_grayscale_text(std::env::var("HYDRA_BP_GRAY_TEXT").as_deref() != Ok("0"));
        // LCD glyphs the same way, per channel (Windows only: the DirectWrite rasterizer
        // knows the style). HYDRA_BP_LCD_PREBLEND=0 turns it off.
        window.set_chromium_subpixel_preblend(
            cfg!(target_os = "windows")
                && std::env::var("HYDRA_BP_LCD_PREBLEND").as_deref() != Ok("0"),
        );
        let env_f32 = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f32>().ok());
        let (contrast, gamma) = gpui::chromium_text_preblend();
        gpui::set_chromium_text_preblend(
            env_f32("HYDRA_BP_TEXT_CONTRAST").unwrap_or(contrast),
            env_f32("HYDRA_BP_TEXT_GAMMA").unwrap_or(gamma),
        );
        // the window closes
        window.on_window_should_close(cx, |_, cx| {
            cx.defer(closed);
            true
        });
        crate::services::analytics::watch_big_picture(window, cx);
        cx.new(|cx| app::BigPicture::new(&path, window, cx))
    });
    let handle = match result {
        Ok(handle) => handle,
        Err(error) => {
            log::error!("big picture window: {error}");
            if startup {
                crate::services::deeplink::show_main_window(cx);
            }
            return;
        }
    };
    let Ok(root) = handle.entity(cx) else {
        return;
    };
    let _ = startup;
    OPEN.with(|o| {
        *o.borrow_mut() = Some(Open {
            window: handle.into(),
            root,
            // on close the main window shows and takes the focus, whatever
            // it was before (the hidden test window leaves it hidden)
            restore_main: !hidden,
        })
    });
    // the main window hides while Big Picture is open
    if let Some(main) = main {
        crate::hydra_cloud::on_main_hidden(cx);
        let _ = main.update(cx, |_, window, _| {
            window.set_visible(false);
            crate::services::analytics::hidden(window);
        });
    }
    if !hidden {
        if defer_fullscreen_show {
            let _ = handle.update(cx, |_, window, _| {
                window.set_visible(true);
                window.activate();
            });
        }
        cx.activate(true);
    }
    // the controllers, for this window
    nav::gamepad::start(handle.into());
    crate::controllers::big_picture_opened(cx);
    // the library's first load
    library::reload(cx);
    crate::services::notifications::refresh_count(cx);
    dev::run_script(handle.into(), cx);
}

/// The main window's library reloaded: Big Picture reads it again while it
/// is open.
pub fn library_changed(cx: &mut App) {
    if is_open() {
        library::reload(cx);
    }
}

/// The account's collections answered a load: the library page takes the same
/// answer.
pub fn collections_loaded(
    result: &Result<serde_json::Value, hydra_core::api::ApiError>,
    cx: &mut App,
) {
    let result = result.as_ref().map_err(drop).cloned();
    if let Some(root) = root() {
        root.update(cx, |root, cx| root.pages.library_collections(result, cx));
    }
}

/// A game's executable was not found: Big Picture's error toast while it is
/// open.
pub fn executable_not_found(cx: &mut App) {
    if !is_open() {
        return;
    }
    components::toast::show_error(
        crate::app::tr("game_details.executable_not_found_title"),
        hydra_bp_data::toast::ToastOptions {
            message: Some(
                crate::app::tr("game_details.executable_not_found_big_picture_description")
                    .to_string(),
            ),
            ..Default::default()
        },
        cx,
    );
}

/// A linked port's saves conflict and its launch stopped. Its page is only
/// in the main window, so Big Picture says what happened.
pub fn port_save_conflict(cx: &mut App) {
    if !is_open() {
        return;
    }
    components::toast::show_error(
        crate::app::tr("game_details.cloud_save_v2_auto_sync_conflict_title"),
        hydra_bp_data::toast::ToastOptions {
            message: Some(
                crate::app::tr("game_details.cloud_save_v2_resolve_before_launch").to_string(),
            ),
            ..Default::default()
        },
        cx,
    );
}

/// Closes the Big Picture window.
pub fn close(cx: &mut App) {
    let Some(window) = window() else {
        return;
    };
    let _ = window.update(cx, |_, window, _| window.remove_window());
    closed(cx);
}

/// Hydra quits: the cleanup runs after the last frame and can take a while,
/// which would leave a frozen full screen picture.
pub fn hide_and_quit(cx: &mut App) {
    let Some(window) = window() else {
        cx.quit();
        return;
    };
    let _ = window.update(cx, |_, window, _| window.set_visible(false));
    // the window only goes away in the event loop, which the quit ends
    cx.spawn(async |cx| {
        cx.background_executor().timer(HIDE_TIME).await;
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// The window closed: the controllers stop and the main window comes back.
fn closed(cx: &mut App) {
    let Some(open) = OPEN.with(|o| o.borrow_mut().take()) else {
        return;
    };
    nav::gamepad::stop();
    pages::library::art::clear();
    crate::controllers::refresh(cx);
    prompts::closed(cx);
    // what was read or dismissed here
    crate::services::notifications::on_remote_change(cx);
    if open.restore_main {
        crate::services::deeplink::show_main_window(cx);
    }
}

/// A screenshot write (the main app's `hub::apply_everywhere`: a like's
/// optimistic patch, its answer or its rollback) on Big Picture's own
/// copies, while Big Picture is open.
pub fn apply_screenshot_edit(id: &str, edit: &hydra_core::screenshots::feed::Edit, cx: &mut App) {
    pages::screenshots::apply_edit(id, edit, cx);
}

/// The main app's `remove_everywhere`: Big Picture's lists drop a deleted
/// screenshot too.
pub fn remove_screenshot(id: &str, cx: &mut App) {
    pages::screenshots::remove(id, cx);
}

/// Opens `path` in Big Picture while it is open. Returns false when it is
/// closed.
pub fn navigate(path: &str, cx: &mut App) -> bool {
    show_path(path, app::BigPicture::push, cx)
}

/// A managed Epic launch failed while the window is open.
pub(crate) use modals::blocked_launch::epic::failed as epic_launch_failed;
/// A managed Epic game can go back to the prefix it used before.
pub(crate) use modals::blocked_launch::epic::older_prefix as epic_older_prefix;

/// [`navigate`], in place of the current entry when `path` is the page
/// already shown: going back then leaves the page instead of showing it
/// again.
pub fn open_page(path: &str, cx: &mut App) -> bool {
    show_path(path, app::BigPicture::open_page, cx)
}

fn show_path(
    path: &str,
    show: fn(&mut app::BigPicture, &str, &mut gpui::Context<app::BigPicture>),
    cx: &mut App,
) -> bool {
    let Some(open) = OPEN.with(|o| o.borrow().clone()) else {
        return false;
    };
    let path = path.to_string();
    let (root, now) = (open.root.clone(), path.clone());
    let done = open.window.update(cx, |_, window, cx| {
        // the background test window never takes the focus
        if !dev::hidden() {
            window.activate();
        }
        root.update(cx, |root, cx| show(root, &now, cx));
    });
    if done.is_err() {
        // a page's own link, from the window's input handling (the window
        // is borrowed until it returns): navigate after it returns
        cx.defer(move |cx| {
            open.root.update(cx, |root, cx| show(root, &path, cx));
        });
    }
    true
}

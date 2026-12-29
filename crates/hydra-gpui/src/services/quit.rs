//! The quit sequence, with each slow step bounded and a watchdog that ends
//! the process if quitting still hangs: a process that lingers keeps the
//! database, the download files and the single-instance pipe locked.
//!
//! Quitting goes through [`request`] (the tray's Quit, closing the window
//! with preferQuitInsteadOfHiding, Restart to update, the update's restart
//! from the tray through [`request_quietly`]): the managed Epic integration
//! shuts down first while the windows are still up, and when that fails the
//! app stays open with an error box. main.rs runs, after the event loop
//! returns: [`before_quit`], the media and page shutdowns, then
//! [`will_quit`] right before `process::exit`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use gpui::App;

/// The bound of the download and Epic steps.
const DOWNLOAD_STEP: Duration = Duration::from_secs(15);
/// Closing the playtime sessions keeps the API's own request timeouts; cap
/// the wait.
const PLAYTIME_STEP: Duration = Duration::from_secs(10);
/// The watchdog, counted from the start of the cleanup and covering every
/// bounded step.
const FORCE_EXIT: Duration = Duration::from_secs(40);

/// Runs `step` on its own thread and waits at most `timeout` for it.
/// Returns false when it timed out (the step keeps running; quitting goes on).
fn settle_within(label: &str, timeout: Duration, step: impl FnOnce() + Send + 'static) -> bool {
    let (done, finished) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name(format!("quit: {label}"))
        .spawn(move || {
            step();
            let _ = done.send(());
        });
    if spawned.is_err() {
        return false;
    }
    match finished.recv_timeout(timeout) {
        Ok(()) => true,
        // a panic in the step drops the sender: settled (the hook logged it)
        Err(mpsc::RecvTimeoutError::Disconnected) => true,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            log::error!(
                "Quit: {label} still pending after {}ms; continuing quit",
                timeout.as_millis()
            );
            false
        }
    }
}

/// A quit request is running.
static CLOSING: AtomicBool = AtomicBool::new(false);

static EXITING: AtomicBool = AtomicBool::new(false);

pub fn mark_exiting() {
    EXITING.store(true, Ordering::SeqCst);
}

pub fn exiting() -> bool {
    EXITING.load(Ordering::SeqCst)
}

#[cfg(windows)]
pub fn detach_window_procs() {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, EnumChildWindows, EnumThreadWindows, FindWindowExW, GWLP_WNDPROC,
        GetWindowThreadProcessId, HWND_MESSAGE, SetWindowLongPtrW,
    };

    unsafe fn detach(hwnd: HWND) {
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_WNDPROC,
                DefWindowProcW as *const () as usize as isize,
            );
        }
    }

    unsafe extern "system" fn on_child(hwnd: HWND, _: LPARAM) -> i32 {
        unsafe { detach(hwnd) };
        1
    }

    unsafe extern "system" fn on_top(hwnd: HWND, _: LPARAM) -> i32 {
        unsafe {
            EnumChildWindows(hwnd, Some(on_child), 0);
            detach(hwnd);
        }
        1
    }

    unsafe {
        let tid = GetCurrentThreadId();
        EnumThreadWindows(tid, Some(on_top), 0);
        let mut prev: HWND = std::ptr::null_mut();
        loop {
            let next = FindWindowExW(HWND_MESSAGE, prev, std::ptr::null(), std::ptr::null());
            if next.is_null() {
                break;
            }
            if GetWindowThreadProcessId(next, std::ptr::null_mut()) == tid {
                detach(next);
            }
            prev = next;
        }
    }
}

/// How long the `quit-refused` sample tries to stop Epic.
const SAMPLE_REFUSAL_DELAY: Duration = Duration::from_secs(2);

/// The quit's first step: the managed Epic integration shuts down, bounded
/// like the other steps. `Err` when it failed or didn't finish.
fn shutdown_epic() -> Result<(), String> {
    if crate::big_picture::pages::game_dev_open("quit-refused") {
        std::thread::sleep(SAMPLE_REFUSAL_DELAY);
        return Err("test".into());
    }
    let (done, finished) = mpsc::channel();
    std::thread::Builder::new()
        .name("quit: stopping Epic operations".into())
        .spawn(move || {
            let _ = done.send(super::epic_managed::shutdown());
        })
        .map_err(|e| e.to_string())?;
    match finished.recv_timeout(DOWNLOAD_STEP) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Disconnected) => Err("panicked".into()),
        Err(mpsc::RecvTimeoutError::Timeout) => Err("timed out".into()),
    }
}

/// Quit: the Epic step, then the quit. When the Epic operations can't be
/// confirmed stopped, the app stays open with an error box, and quitting
/// again tries again. `force` (the
/// `--quit-after` test switch) quits anyway.
pub fn request(_cx: &mut App, force: bool) {
    start(force, None, None);
}

pub type Refused = Box<dyn FnOnce(&mut App) + Send>;

pub fn request_or(_cx: &mut App, refused: Refused) -> bool {
    if CLOSING.load(Ordering::SeqCst) {
        return false;
    }
    start(false, None, Some(refused));
    true
}

/// A quit nobody asked for (the update's restart while Hydra waits in the
/// tray).
#[derive(Clone, Copy)]
pub struct Quiet {
    /// Asked again once Epic's operations stopped, right before the quit:
    /// false calls it off when nothing was stopped (no managed Epic
    /// integration). Otherwise the quit goes on: stopped operations can't
    /// be started again here.
    pub proceed: fn(&mut App) -> bool,
    /// The app stays open: Epic's operations couldn't be stopped (no error
    /// box), or `proceed` called the quit off.
    pub refused: fn(&mut App),
}

/// [`request`] for a [`Quiet`] quit. False when a quit is already running.
pub fn request_quietly(_cx: &mut App, quiet: Quiet) -> bool {
    if CLOSING.load(Ordering::SeqCst) {
        return false;
    }
    start(false, Some(quiet), None);
    true
}

fn start(force: bool, quiet: Option<Quiet>, refused: Option<Refused>) {
    if CLOSING.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::ui_thread::spawn(
        "quit-request",
        shutdown_epic,
        move |result, cx| match result {
            Ok(()) => {
                if let Some(quiet) = quiet
                    && !(quiet.proceed)(cx)
                    && super::epic_managed::resume_after_shutdown()
                {
                    CLOSING.store(false, Ordering::SeqCst);
                    (quiet.refused)(cx);
                    return;
                }
                super::epic_managed::mark_shut_down();
                crate::big_picture::hide_and_quit(cx);
            }
            Err(error) if force => {
                log::error!("Epic operation shutdown failed ({error}); quitting anyway");
                super::epic_managed::mark_shut_down();
                cx.quit();
            }
            Err(error) => {
                CLOSING.store(false, Ordering::SeqCst);
                log::error!(
                    "Epic operation shutdown is unconfirmed; application remains open ({error})"
                );
                if let Some(quiet) = quiet {
                    (quiet.refused)(cx);
                    return;
                }
                if let Some(refused) = refused {
                    refused(cx);
                }
                if !crate::big_picture::prompts::tell_quit_refused(cx) {
                    show_refused();
                }
            }
        },
    );
}

/// The system's error box: Hydra stays open.
pub fn show_refused() {
    if hydra_core::test_mode::block("the system's error box") {
        return;
    }
    let (title, description) = (
        crate::app::tr("settings.epic_games").to_string(),
        crate::app::tr("settings.epic_shutdown_failed").to_string(),
    );
    std::thread::Builder::new()
        .name("epic-shutdown-error".into())
        .spawn(move || {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title(title)
                .set_description(description)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
        })
        .ok();
}

/// After the social windows' session is saved: the watchdog, then pause the
/// active download (its progress is saved and it resumes on the next start)
/// and close the running games' playtime sessions.
pub fn before_quit() {
    std::thread::Builder::new()
        .name("quit watchdog".into())
        .spawn(|| {
            std::thread::sleep(FORCE_EXIT);
            log::error!(
                "Application did not exit {}ms after quitting; forcing exit",
                FORCE_EXIT.as_millis()
            );
            mark_exiting();
            std::process::exit(0);
        })
        .ok();

    // the Epic shutdown ran in `request`; a quit that didn't go
    // through it (the OS ending the session, the last window closed) stops
    // the Epic operations here, and goes on either way.
    if !super::epic_managed::is_shut_down() {
        settle_within("stopping Epic operations", DOWNLOAD_STEP, || {
            if let Err(error) = super::epic_managed::shutdown() {
                log::error!("Epic operation shutdown failed while quitting: {error}");
            }
        });
    }
    if let Some(manager) = super::downloads::manager() {
        // no Real-Debrid magnet prepared in the background starts a download
        // on the way out
        manager.cancel_pending_debrid_preparations();
    }
    super::power_save::reset();
    if let Some(manager) = super::downloads::manager() {
        settle_within("pausing the active download", DOWNLOAD_STEP, move || {
            manager.pause_active_for_quit();
            manager.shutdown_torrent();
        });
    }
    // the souvenir watchers stop and the emulators' souvenir sessions
    // (RetroArch's log, PPSSPP's config copy, DuckStation's LogToFile) are
    // cleaned up.
    settle_within("stopping emulator capture sessions", PLAYTIME_STEP, || {
        hydra_emulators::session::stop_all_souvenir_capture_sessions()
    });
    // the running games' playtime sessions close; the single-instance pipe
    // closes with the process.
    settle_within(
        "saving the playtime of running games",
        PLAYTIME_STEP,
        || super::games::close_all_for_quit(PLAYTIME_STEP),
    );
}

/// Right before the process exits.
pub fn will_quit() {
    log::info!("Application will quit");
    // stop the screenshot hotkey, give its telemetry 2s to flush
    crate::screenshots::shutdown();
}

//! Big Picture's Classics launch errors, in its own English (Big Picture
//! hard-codes these strings):
//!
//! - The game page's launch: its toasts (the ones that open Settings carry
//!   an Open Settings action and go to Settings) and the "RPCS3 is already
//!   running" confirmation.
//! - The library's launch: its toasts, "Launch failed" otherwise.
//!
//! Both ignore `RECOMPILATION_ALREADY_RUNNING` (the port is already open);
//! the codes they don't list (the PS4 PKG ones, `RECOMPILATION_NEEDS_UPDATE`,
//! `RECOMPILATION_LAUNCH_FAILED`) fall back to "Launch failed".

use std::cell::RefCell;
use std::time::Instant;

use gpui::{App, Window};
use hydra_bp_data::toast::{FallbackVisual, ToastAction, ToastOptions};
use hydra_emulators::launch::LaunchError;

use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::toast;
use crate::big_picture::nav::{self, Handler};
use crate::services::classics::{self, Origin};

/// A toast of the game page's launch.
struct Notice {
    title: &'static str,
    message: &'static str,
    success: bool,
    opens_settings: bool,
}

/// A failure notice.
const fn failure(title: &'static str, message: &'static str, opens_settings: bool) -> Notice {
    Notice {
        title,
        message,
        success: false,
        opens_settings,
    }
}

/// The notice for the codes the others don't cover.
const FALLBACK: Notice = failure(
    "Launch failed",
    "Hydra could not launch this Classics game.",
    false,
);

/// The game page's notice for `error`, else [`FALLBACK`].
fn game_notice(error: &LaunchError) -> Notice {
    match error {
        LaunchError::EmulatorNotConfigured { .. } => failure(
            "Emulator not configured",
            "Configure the emulator for this platform before launching.",
            true,
        ),
        LaunchError::BiosNotConfigured { .. } => failure(
            "BIOS not configured",
            "Add the BIOS files for this platform before launching.",
            true,
        ),
        LaunchError::RetroArchNotConfigured => failure(
            "RetroArch not configured",
            "Configure RetroArch before launching this game.",
            true,
        ),
        LaunchError::CoreNotInstalled => failure(
            "Core not installed",
            "Download the RetroArch core for this platform before launching.",
            true,
        ),
        LaunchError::PlatformUnknown => failure(
            "Platform not supported",
            "Hydra could not identify an emulator for this platform.",
            false,
        ),
        LaunchError::RecompilationNeedsSetup { .. } => failure(
            "PC version not ready",
            "Open this game in Hydra to choose the ROM for its PC version.",
            false,
        ),
        LaunchError::NoDisc => failure(
            "No disc found",
            "Add or rescan discs for this Classics game before launching.",
            false,
        ),
        LaunchError::DiscMissing => failure(
            "Game file not found",
            "This game's file isn't where it used to be. If you moved it, choose its new location in Hydra.",
            false,
        ),
        LaunchError::RecompilationNeedsPortUpdate { .. } => failure(
            "Update needed",
            "Update this game once in Hydra before playing it.",
            false,
        ),
        LaunchError::RecompilationFolderMissing { .. } => failure(
            "Game folder not found",
            "This game's folder isn't where it used to be. If you moved it, link it again in Hydra.",
            false,
        ),
        LaunchError::RecompilationProgramMissing { .. } => failure(
            "Game program not found",
            "This game's program is missing from its folder. Update or reinstall it in Hydra.",
            false,
        ),
        LaunchError::PkgInstalling => Notice {
            title: "Installing PKG",
            message: "Installing the package in RPCS3. Once it finishes, press Play again to launch the game.",
            success: true,
            opens_settings: false,
        },
        LaunchError::PkgUnreadable => failure(
            "Unsupported PKG",
            "Hydra could not read this package. Install and launch it from RPCS3 directly.",
            false,
        ),
        _ => FALLBACK,
    }
}

/// The library's toast for `error`, else "Launch failed".
fn library_toast(error: &LaunchError) -> (&'static str, &'static str) {
    match error {
        LaunchError::RetroArchNotConfigured => (
            "RetroArch not configured",
            "Configure RetroArch in Settings before launching this game.",
        ),
        LaunchError::CoreNotInstalled => (
            "Core not installed",
            "Download the RetroArch core for this platform in Settings.",
        ),
        LaunchError::EmulatorNotConfigured { .. } => (
            "Emulator not configured",
            "Configure the emulator for this platform in Settings.",
        ),
        LaunchError::BiosNotConfigured { .. } => (
            "BIOS not configured",
            "Add the BIOS files for this platform in Settings.",
        ),
        LaunchError::RecompilationNeedsSetup { .. } => (
            "PC version not ready",
            "Open this game in Hydra to choose the ROM for its PC version.",
        ),
        LaunchError::NoDisc => (
            "No disc found",
            "Add or rescan discs for this Classics game before launching.",
        ),
        LaunchError::DiscMissing => (
            "Game file not found",
            "This game's file isn't where it used to be. If you moved it, choose its new location in Hydra.",
        ),
        LaunchError::RecompilationNeedsPortUpdate { .. } => (
            "Update needed",
            "Update this game once in Hydra before playing it.",
        ),
        LaunchError::RecompilationFolderMissing { .. } => (
            "Game folder not found",
            "This game's folder isn't where it used to be. If you moved it, link it again in Hydra.",
        ),
        LaunchError::RecompilationProgramMissing { .. } => (
            "Game program not found",
            "This game's program is missing from its folder. Update or reinstall it in Hydra.",
        ),
        _ => (FALLBACK.title, FALLBACK.message),
    }
}

/// The game page's launch of a Classics game (its disc, `force` to start
/// it again): the "launch" cue, then the launch.
pub fn launch_from_game_page(object_id: &str, disc: Option<String>, force: bool) {
    nav::audio::play(nav::audio::Cue::Launch);
    classics::launch_from(Origin::BigPictureGame, object_id, disc, force);
}

/// Opens Settings in Big Picture.
fn open_settings(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| root.navigate("/settings", false, cx));
    }
}

/// A failed launch from the game page.
pub fn game_page_error(object_id: &str, disc: Option<String>, error: LaunchError, cx: &mut App) {
    log::error!(
        "Failed to launch classics game {object_id} from Big Picture: {}",
        error.code()
    );
    match error {
        LaunchError::EmulatorAlreadyRunning => {
            // the launch waits for the confirmation
            PENDING.with(|p| {
                let mut p = p.borrow_mut();
                p.launch = Some((object_id.to_string(), disc));
                p.motion.set_visible(true, Instant::now());
            });
            redraw(cx);
        }
        // The port is already open: nothing failed.
        LaunchError::RecompilationAlreadyRunning => {}
        LaunchError::Ps4PkgNeedsExtraction(_) | LaunchError::Ps4PkgJobRunning => {
            ps4_package(&error, cx);
        }
        error => {
            let notice = game_notice(&error);
            let mut options: ToastOptions<Handler> = ToastOptions {
                message: Some(notice.message.to_string()),
                ..Default::default()
            };
            if notice.opens_settings {
                options.fallback_visual = Some(FallbackVisual::Settings);
                options.action = Some(ToastAction {
                    label: "Open Settings".into(),
                    on_click: Handler::new(|_, cx| {
                        crate::big_picture::navigate("/settings", cx);
                    }),
                });
            }
            if notice.success {
                toast::show_success(notice.title, options, cx);
            } else {
                toast::show_error(notice.title, options, cx);
            }
            if notice.opens_settings {
                open_settings(cx);
            }
        }
    }
}

/// A PS4 package that can't be played yet: asks to extract it, or says that
/// another job runs. False for the other errors.
fn ps4_package(error: &LaunchError, cx: &mut App) -> bool {
    match error {
        LaunchError::Ps4PkgNeedsExtraction(object_id) => {
            crate::big_picture::prompts::ask_ps4_extraction(object_id, cx);
        }
        LaunchError::Ps4PkgJobRunning => toast::show_warning(
            crate::app::tr("game_details.ps4_pkg_busy"),
            Default::default(),
            cx,
        ),
        _ => return false,
    }
    true
}

/// A failed launch from the library.
pub fn library_error(error: &LaunchError, cx: &mut App) {
    log::error!(
        "Failed to launch classics game from Big Picture's library: {}",
        error.code()
    );
    // The port is already open: nothing failed.
    if *error == LaunchError::RecompilationAlreadyRunning {
        return;
    }
    if ps4_package(error, cx) {
        return;
    }
    let (title, message) = library_toast(error);
    toast::show_error(
        title,
        ToastOptions {
            message: Some(message.to_string()),
            ..Default::default()
        },
        cx,
    );
}

// ---- the game page's "RPCS3 is already running" confirmation -------------

#[derive(Default)]
struct Pending {
    /// The launch waiting for the confirmation: the game and its disc path
    launch: Option<(String, Option<String>)>,
    motion: ModalMotion,
}

thread_local! {
    static PENDING: RefCell<Pending> = RefCell::new(Pending::default());
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Closes the confirmation.
fn close(cx: &mut App) {
    PENDING.with(|p| p.borrow_mut().motion.set_visible(false, Instant::now()));
    redraw(cx);
}

/// The game page closed (another game, or another page): its pending
/// launch goes with it.
pub fn reset() {
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        p.launch = None;
        p.motion.hide_now();
    });
}

/// The game page's "RPCS3 is already running" confirmation for `object_id`
/// while a launch waits (the page draws it with its other modals; it goes
/// to the modal layer). Launch Anyway launches again with `force`.
pub fn render_pending(object_id: Option<&str>, window: &mut Window) {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = Instant::now();
    let mounted = PENDING.with(|p| {
        let p = p.borrow();
        p.motion.mounted(now)
            && p.launch
                .as_ref()
                .is_some_and(|(id, _)| Some(id.as_str()) == object_id)
    });
    if !mounted {
        return;
    }
    let motion = PENDING.with(|p| std::mem::take(&mut p.borrow_mut().motion));
    let modal = ConfirmationModal {
        layer_id: "classics-launch-already-running-confirmation".into(),
        title: "RPCS3 is already running".into(),
        description: "Close the current RPCS3 session before launching this game, or force Hydra to start it again.".into(),
        confirm_label: "Launch Anyway".into(),
        cancel_label: "Cancel".into(),
        on_close: Handler::new(|_, cx| close(cx)),
        on_confirm: Handler::new(|_, cx| {
            // (kept: the modal plays its exit for this game)
            let pending = PENDING.with(|p| p.borrow().launch.clone());
            close(cx);
            if let Some((object_id, disc)) = pending {
                launch_from_game_page(&object_id, disc, true);
            }
        }),
        loading: false,
        danger: false,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&motion, window);
    PENDING.with(|p| p.borrow_mut().motion = motion);
    if let Some(modal) = modal {
        crate::big_picture::components::modal::layer_portal(modal);
    }
}

//! Gives the front to a game that shows its first window.

use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication};

pub fn start() {
    hydra_launch::mac_wine::front::install(|pid| {
        crate::ui_thread::invoke(move |_| hand_over(pid));
    });
}

fn hand_over(pid: u32) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let hydra = NSApplication::sharedApplication(main);
    // the user may have gone elsewhere by now
    if !hydra.isActive() {
        return;
    }
    let game: Option<Retained<NSRunningApplication>> = i32::try_from(pid)
        .ok()
        .and_then(NSRunningApplication::runningApplicationWithProcessIdentifier);
    let Some(game) = game else {
        log::warn!("[mac_front] macOS doesn't know the game's process {pid} as an app");
        return;
    };
    let none = NSApplicationActivationOptions::empty();
    // since macOS 14 an app only gets the front from the one that has it
    let accepted = if hydra.respondsToSelector(sel!(yieldActivationToApplication:)) {
        hydra.yieldActivationToApplication(&game);
        game.activateFromApplication_options(&NSRunningApplication::currentApplication(), none)
    } else {
        game.activateWithOptions(none)
    };
    log::info!("[mac_front] gave the front to {pid}: {accepted}");
}

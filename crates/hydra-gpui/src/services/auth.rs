//! Signing in (the auth window in auth_window.rs) and out (a confirmation
//! modal, then [`sign_out`]).

use gpui::App;
use hydra_db::keys;
use serde_json::Value;

use crate::app::{self, tr};
use crate::components::modal::{self, Confirm};
use crate::components::toast;
use crate::shell;

/// The auth window on its sign-in page.
pub fn sign_in(cx: &mut App) {
    super::auth_window::open(super::auth_window::Page::SignIn, cx);
}

/// The sign-out confirmation, then the sign-out, the toast and the home page.
pub fn confirm_sign_out(cx: &mut App) {
    modal::confirm(
        Confirm::new(
            tr("user_profile.sign_out_modal_title"),
            tr("user_profile.sign_out_modal_text"),
            tr("user_profile.sign_out"),
            tr("user_profile.cancel"),
            true,
            |_, cx| {
                sign_out(cx);
                toast::success(tr("user_profile.successfully_signed_out"), cx);
                shell::navigate("/", cx);
            },
        ),
        cx,
    );
}

/// The session, the library and the downloads go.
pub fn sign_out(cx: &mut App) {
    hydra_analytics::track(hydra_analytics::Event::SignOut);
    // the cached user details
    app::storage_remove("userDetails");
    crate::services::steam_sync::reset_startup();
    // social.on_sign_out: the chat window and its state, the friends
    crate::services::realtime::close();
    crate::chat_window::close(cx);
    crate::services::chat::on_sign_out(cx);
    crate::notices::signed_out(cx);
    // the friends snapshot and window belong to the old account
    crate::friends_window::on_sign_out(cx);
    crate::services::downloads::stop_active();
    crate::services::achievements::on_signed_out();
    hydra_core::souvenir_worker::stop();
    let core = app::core();
    core.api.clear_session();
    if let Err(error) = core.db.remove_backups() {
        log::warn!("could not remove the damaged database's backup: {error}");
    }
    // A sync that still runs writes under this lock, for the old session only.
    hydra_core::library_actions::with_write_lock(|| {
        for sublevel in [keys::GAMES, keys::DOWNLOADS, keys::DOWNLOAD_LAYOUT_STATE] {
            for (key, _) in core.db.entries::<Value>(sublevel).unwrap_or_default() {
                let _ = core.db.delete_in(sublevel, &key);
            }
        }
    });
    // the emulator and RetroArch scan data
    hydra_emulators::config::reset_scan_data(&core.db);
    app::reload_user(cx);
    shell::reload_library(cx);
    crate::services::downloads::touch(cx);
}

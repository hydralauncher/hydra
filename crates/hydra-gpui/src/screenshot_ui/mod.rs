//! The screens that show uploaded screenshots: the game page's sidebar box,
//! the viewer, the "View all" modal and the profile tab's cards. The API model, paths and the feed ledger are hydra-core's
//! `screenshots::feed`; the local (not uploaded) screenshots come from
//! `crate::screenshots`.
//!
//! - `hub`: what every screenshot view shares: the spoiler / sensitive
//!   reveals, likes in flight, the images, this game's local screenshots
//!   and the write bus (a like or a removal reaches every list).
//! - `feed`: a paged screenshot list as an entity.
//! - `widgets`: the like chip, the thumbnails, the cards and the local tile.
//! - `game_box`: the game page's sidebar section.
//! - `viewer`: the screenshot viewer (uploaded or local), over the window.
//! - `modal`: the "View all" modal (Mine / Community, the sort toggle).

mod comments;
pub mod feed;
mod game_box;
mod hub;
mod images;
mod local_mock;
mod manage;
mod mine;
pub(crate) mod modal;
mod panel;
mod review;
pub(crate) mod rich_body;
mod viewer;
pub mod widgets;

use std::sync::OnceLock;
use std::time::Instant;

use gpui::{App, SharedString};
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::feed::Screenshot;
use serde_json::Value;

pub use feed::{Feed, Source};
pub use game_box::GameBox;
/// Big Picture's cards refresh an expired picture through the same refresher.
pub use hub::refresh_image;
/// Big Picture's like chips call the main app's toggle.
pub use hub::toggle_like;
pub use hub::{Hub, hub, notify_my_game_screenshots_changed};
pub use local_mock::open as open_mock_local;
/// The danger zone's local side under HYDRA_SCREENSHOTS_MOCK.
pub mod mock_local {
    pub use super::local_mock::{
        broadcast_now, count_files_for_game, delete_files_for_game, for_game,
    };
}
/// Big Picture's lightbox: the same update with its own toasts, the same
/// delete, the same comment requests.
pub use comments::{
    request_comment_delete, request_comment_report, request_edit, request_post, request_vote,
};
pub use hub::{delete_screenshot, fetch_screenshot};
pub use manage::entity as manage_entity;
/// Big Picture's manage modal saves through the same update.
pub use manage::update_screenshot;
pub use manage::{UpdateDone, update_screenshot_with};
pub use modal::{entity as modal_entity, open_modal};
pub use review::is_mock_local;
pub use viewer::{Entry, NavList, entity as viewer_entity, open_by_id, open_viewer};

/// SCREENSHOTS_PAGE_SIZE
pub const PAGE_SIZE: usize = hydra_core::screenshots::feed::PAGE_SIZE;

pub fn install(cx: &mut App) {
    if mock_enabled() {
        install_mock();
    }
    hub::install(cx);
    viewer::install(cx);
    modal::install(cx);
    manage::install(cx);
}

/// The SCREENSHOTS feature flag is on.
pub fn enabled() -> bool {
    mock_enabled() || crate::services::features::enabled("SCREENSHOTS")
}

/// The SCREENSHOT_COMMENTS feature flag is on.
pub fn comments_enabled() -> bool {
    mock_enabled() || crate::services::features::enabled("SCREENSHOT_COMMENTS")
}

/// `HYDRA_SCREENSHOTS_MOCK=1` (dev only): fake uploaded screenshots and
/// comments, every action answered in memory (hydra-core
/// `screenshots::mock`), the features on.
pub fn mock_enabled() -> bool {
    std::env::var_os("HYDRA_SCREENSHOTS_MOCK").is_some()
}

fn install_mock() {
    let user = crate::app::user_details();
    let field = |k: &str| {
        user.as_ref()
            .and_then(|u| u.get(k))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let me = hydra_core::screenshots::feed::Author {
        id: field("id").unwrap_or_else(|| "mock-me".into()),
        display_name: field("displayName").unwrap_or_else(|| "You".into()),
        profile_image_url: field("profileImageUrl"),
        background_image_url: None,
    };
    log::info!(target: "main", "HYDRA_SCREENSHOTS_MOCK: screenshots answered in memory");
    hydra_core::screenshots::mock::install(me, crate::app::now_ms());
    local_mock::seed_now();
}

/// t(key, { ns: "screenshots" })
pub fn t(key: &str) -> SharedString {
    crate::app::tr(&format!("screenshots.{key}"))
}

pub fn t_with(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    crate::app::tr_with(&format!("screenshots.{key}"), args)
}

/// The signed-in user's id.
pub fn viewer_id() -> Option<String> {
    crate::app::user_details()
        .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.is_empty())
}

/// The screenshot preferences, resolved from the user's preferences.
pub fn preferences() -> hydra_core::screenshots::ScreenshotPreferences {
    hydra_core::screenshots::preferences::resolve(&crate::services::prefs::get())
}

/// The screenshot's game title, else "custom game" or "unknown game".
pub fn game_title(s: &Screenshot) -> SharedString {
    match s.game_title.as_deref().filter(|t| !t.is_empty()) {
        Some(title) => title.to_string().into(),
        None if s.is_custom_game => t("custom_game"),
        None => t("unknown_game"),
    }
}

/// A local screenshot's title.
pub fn local_title(s: &LocalScreenshot) -> SharedString {
    hydra_core::screenshots::mine::local_title(s)
        .to_string()
        .into()
}

/// A date and time in the UI language.
pub fn format_date_time(ms: i64) -> String {
    let language = crate::app::i18n().language().to_string();
    hydra_i18n::date::format_date_time(&language, ms)
}

/// How long ago, in the UI language ("5 minutes ago").
pub fn format_distance(ms: i64) -> String {
    let language = crate::app::i18n().language().to_string();
    hydra_i18n::date::format_distance(&language, ms, crate::app::now_ms(), true)
}

/// Monotonic milliseconds for the feed ledger.
pub(crate) fn mono_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// The game page's path for a screenshot's game (None: custom games and
/// screenshots without a game).
pub fn game_path(s: &Screenshot) -> Option<String> {
    s.links_to_game().then(|| {
        crate::nav::GameRoute {
            shop: s.shop.clone(),
            object_id: s.object_id.clone().unwrap_or_default(),
            title: game_title(s).to_string(),
        }
        .path()
    })
}

/// `/profile/:id` of a screenshot's owner.
pub fn profile_path(user_id: &str) -> String {
    format!("/profile/{}", crate::nav::encode(user_id))
}

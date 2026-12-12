//! The ids of the Big Picture shell and the pathname helpers (sidebar item,
//! content entry region, game route).

use crate::service::{FocusDirection, FocusOverrideTarget};

pub const BIG_PICTURE_APP_LAYER_ID: &str = "big-picture-app-layer";
pub const BIG_PICTURE_SHELL_REGION_ID: &str = "big-picture-shell";
pub const BIG_PICTURE_SIDEBAR_REGION_ID: &str = "big-picture-sidebar";
pub const BIG_PICTURE_CONTENT_REGION_ID: &str = "big-picture-content";
pub const BIG_PICTURE_HEADER_REGION_ID: &str = "header";

/// The focus ids of the sidebar's navigation items.
pub mod sidebar_item_ids {
    pub const HOME: &str = "big-picture-sidebar-home";
    pub const CATALOGUE: &str = "big-picture-sidebar-catalogue";
    pub const LIBRARY: &str = "big-picture-sidebar-library";
    pub const DOWNLOADS: &str = "big-picture-sidebar-downloads";
    pub const SETTINGS: &str = "big-picture-sidebar-settings";
    pub const COMPONENT_LAB: &str = "big-picture-sidebar-component-lab";
}

pub const BIG_PICTURE_SIDEBAR_POWER_ID: &str = "big-picture-sidebar-power";
pub const BIG_PICTURE_SIDEBAR_PROFILE_ID: &str = "big-picture-sidebar-profile";
pub const BIG_PICTURE_SIDEBAR_NOTIFICATIONS_ID: &str = "big-picture-sidebar-notifications";
pub const BIG_PICTURE_SIDEBAR_LIBRARY_SEARCH_ID: &str = "big-picture-sidebar-library-search";
pub const BIG_PICTURE_SIDEBAR_LIBRARY_LIST_REGION_ID: &str = "big-picture-sidebar-library-list";
pub const BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_ALL_ID: &str =
    "big-picture-sidebar-library-filter-all";
pub const BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_READY_TO_PLAY_ID: &str =
    "big-picture-sidebar-library-filter-ready-to-play";
pub const BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_RECENTLY_PLAYED_ID: &str =
    "big-picture-sidebar-library-filter-recently-played";
pub const BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_FAVORITES_ID: &str =
    "big-picture-sidebar-library-filter-favorites";

// The regions each page is entered through.

pub const HOME_PAGE_REGION_ID: &str = "home-page";
pub const CATALOGUE_GRID_REGION_ID: &str = "catalogue-grid";
pub const LIBRARY_PAGE_REGION_ID: &str = "library-page";
pub const DOWNLOADS_PAGE_REGION_ID: &str = "downloads-page";
pub const SETTINGS_PAGE_REGION_ID: &str = "settings-page";
pub const PROFILE_PAGE_REGION_ID: &str = "profile-page";
pub const GAME_PAGE_REGION_ID: &str = "game-page";

/// The shop and object id of a game route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BigPictureGameRouteMatch {
    pub shop: String,
    pub object_id: String,
}

/// The focus id of a game in the sidebar's library list.
pub fn get_big_picture_sidebar_library_game_focus_id(shop: &str, object_id: &str) -> String {
    format!("big-picture-sidebar-library-game:{shop}:{object_id}")
}

/// Drops trailing slashes and the `/big-picture` prefix.
pub fn normalize_big_picture_pathname(pathname: &str) -> String {
    let trimmed = pathname.trim_end_matches('/');
    let without_trailing_slash = if trimmed.is_empty() { "/" } else { trimmed };

    if without_trailing_slash == "/big-picture" {
        return "/".to_string();
    }

    if let Some(rest) = without_trailing_slash.strip_prefix("/big-picture/") {
        // The rest keeps its leading slash.
        let sliced = &without_trailing_slash[without_trailing_slash.len() - rest.len() - 1..];

        return if sliced.is_empty() {
            "/".to_string()
        } else {
            sliced.to_string()
        };
    }

    without_trailing_slash.to_string()
}

/// Decodes every percent-escape. `None` for a `%` not followed by two hex
/// digits, or for escapes that are not valid UTF-8.
fn decode_uri_component(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] != b'%' {
            decoded.push(bytes[index]);
            index += 1;
            continue;
        }

        let high = (*bytes.get(index + 1)? as char).to_digit(16)?;
        let low = (*bytes.get(index + 2)? as char).to_digit(16)?;

        decoded.push((high * 16 + low) as u8);
        index += 3;
    }

    String::from_utf8(decoded).ok()
}

/// Matches `/game/<shop>/<objectId>` exactly (two non-empty segments,
/// nothing after) and percent-decodes both. A malformed percent-escape
/// gives `None`.
pub fn get_big_picture_game_route_match(pathname: &str) -> Option<BigPictureGameRouteMatch> {
    let normalized_pathname = normalize_big_picture_pathname(pathname);
    let (shop, object_id) = match_game_route(&normalized_pathname)?;

    Some(BigPictureGameRouteMatch {
        shop: decode_uri_component(shop)?,
        object_id: decode_uri_component(object_id)?,
    })
}

/// The regex `^\/game\/([^/]+)\/([^/]+)$` on a normalized pathname.
fn match_game_route(normalized_pathname: &str) -> Option<(&str, &str)> {
    let rest = normalized_pathname.strip_prefix("/game/")?;
    let (shop, object_id) = rest.split_once('/')?;

    if shop.is_empty() || object_id.is_empty() || object_id.contains('/') {
        return None;
    }

    Some((shop, object_id))
}

/// Whether [`get_big_picture_game_route_match`] would match, for the
/// helpers that only branch on it. It tests the route shape without
/// decoding, so a malformed percent-escape still counts as a game route.
fn is_game_route(normalized_pathname: &str) -> bool {
    match_game_route(normalized_pathname).is_some()
}

/// The sidebar item a pathname highlights. `is_dev` is true in dev builds
/// (the component lab only exists there). `None` on a game page, which
/// highlights no sidebar item.
pub fn get_big_picture_sidebar_item_id_from_pathname(
    pathname: &str,
    is_dev: bool,
) -> Option<&'static str> {
    let normalized_pathname = normalize_big_picture_pathname(pathname);

    if is_game_route(&normalized_pathname) {
        return None;
    }

    if normalized_pathname.starts_with("/component-lab") {
        return Some(if is_dev {
            sidebar_item_ids::COMPONENT_LAB
        } else {
            sidebar_item_ids::HOME
        });
    }

    if normalized_pathname.starts_with("/catalogue") {
        return Some(sidebar_item_ids::CATALOGUE);
    }

    if normalized_pathname.starts_with("/downloads") {
        return Some(sidebar_item_ids::DOWNLOADS);
    }

    if normalized_pathname.starts_with("/settings") {
        return Some(sidebar_item_ids::SETTINGS);
    }

    if normalized_pathname.starts_with("/profile") {
        return Some(BIG_PICTURE_SIDEBAR_PROFILE_ID);
    }

    if normalized_pathname.starts_with("/library") {
        return Some(sidebar_item_ids::LIBRARY);
    }

    Some(sidebar_item_ids::HOME)
}

/// The region a page is entered through, or `None` for an unknown route.
pub fn get_big_picture_content_entry_region_id_from_pathname(
    pathname: &str,
) -> Option<&'static str> {
    let normalized_pathname = normalize_big_picture_pathname(pathname);

    if normalized_pathname == "/" {
        return Some(HOME_PAGE_REGION_ID);
    }

    if normalized_pathname.starts_with("/catalogue") {
        return Some(CATALOGUE_GRID_REGION_ID);
    }

    if normalized_pathname.starts_with("/library") {
        return Some(LIBRARY_PAGE_REGION_ID);
    }

    if normalized_pathname.starts_with("/downloads") {
        return Some(DOWNLOADS_PAGE_REGION_ID);
    }

    if normalized_pathname.starts_with("/settings") {
        return Some(SETTINGS_PAGE_REGION_ID);
    }

    if normalized_pathname.starts_with("/profile") {
        return Some(PROFILE_PAGE_REGION_ID);
    }

    if is_game_route(&normalized_pathname) {
        return Some(GAME_PAGE_REGION_ID);
    }

    None
}

/// Where the sidebar sends focus when a route is opened (ignores the
/// remembered focus).
pub fn get_big_picture_content_route_entry_target_from_pathname(
    pathname: &str,
) -> FocusOverrideTarget {
    match get_big_picture_content_entry_region_id_from_pathname(pathname) {
        None => FocusOverrideTarget::Region {
            region_id: BIG_PICTURE_CONTENT_REGION_ID.to_string(),
            entry_direction: Some(FocusDirection::Right),
            initial_focus_id: None,
            prefer_remembered_focus: None,
        },
        Some(region_id) => FocusOverrideTarget::Region {
            region_id: region_id.to_string(),
            entry_direction: Some(FocusDirection::Right),
            initial_focus_id: None,
            prefer_remembered_focus: Some(false),
        },
    }
}

/// Where "right" from the sidebar returns to (keeps the remembered
/// focus).
pub fn get_big_picture_content_sidebar_return_target_from_pathname(
    pathname: &str,
) -> FocusOverrideTarget {
    let region_id = get_big_picture_content_entry_region_id_from_pathname(pathname)
        .unwrap_or(BIG_PICTURE_CONTENT_REGION_ID);

    FocusOverrideTarget::Region {
        region_id: region_id.to_string(),
        entry_direction: Some(FocusDirection::Right),
        initial_focus_id: None,
        prefer_remembered_focus: None,
    }
}

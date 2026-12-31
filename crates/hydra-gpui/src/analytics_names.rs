//! The names analytics knows Hydra's buttons and screens by. The one place where
//! an element id becomes a name: nothing but a `&'static str` written here
//! reaches hydra-analytics, so an id with a game, a person or a path in it
//! can't leave the app. The web app's names
//! (`web/src/services/analytics/names.ts`) are used wherever Hydra has the same
//! button or screen.
//!
//! Looked up once per click, without allocating or formatting.

use gpui::ElementId;

/// Any button or screen without a name here.
pub const OTHER: &str = "other";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// Its name, and which of the elements with that name it is ([`detail`]).
    Button(&'static str, Option<&'static str>),
    /// Not a button, or one that is counted by hand where it acts.
    Skip,
    Unknown,
}

/// The button an element id stands for.
pub fn element(id: &ElementId) -> Found {
    match id {
        ElementId::Name(name) => button(name),
        // ("repack", 3)
        ElementId::NamedInteger(name, index) => match button(name) {
            Found::Button(button, detail) => {
                let index = usize::try_from(*index).unwrap_or(usize::MAX);
                Found::Button(button, item(name, index).or(detail))
            }
            other => other,
        },
        _ => Found::Unknown,
    }
}

/// The same for an id given as text (Big Picture's focus ids).
pub fn button(id: &str) -> Found {
    if is_skipped(id) {
        return Found::Skip;
    }
    match exact(id)
        .or_else(|| menu_row(id))
        .or_else(|| big_picture_menu_row(id))
        .or_else(|| indexed_row(id))
        .or_else(|| by_end(id))
        .or_else(|| prefixed(id))
    {
        Some(name) => Found::Button(name, detail(id)),
        None => Found::Unknown,
    }
}

/// Counted where they act (`services::analytics::pressed`), because they act
/// on the press or on keys of their own; and areas whose click only keeps it
/// from what is under them.
fn is_skipped(id: &str) -> bool {
    matches!(
        id,
        "sort-trigger"
            | "filters-trigger"
            | "sidebar-filters"
            | "playable"
            | "chat-window"
            | "crop-toolbar"
            | "lightbox-frame"
            | "lightbox-top"
            | "viewer-top"
            | "viewer-panel"
            | "viewer-state"
            | "video-controls"
            | "level-up"
    ) || [
        "dropdown-item-",
        "tray-menu-row-",
        "big-picture-virtual-keyboard-key-",
    ]
    .iter()
    .any(|prefix| id.starts_with(prefix))
}

/// A row of a context menu: `cm-<item>`.
fn menu_row(id: &str) -> Option<&'static str> {
    let item = id.strip_prefix("cm-")?;
    let item = item
        .strip_prefix("sub-")
        .or_else(|| item.strip_prefix("2-"))
        .unwrap_or(item);
    Some(menu_item(item))
}

/// A row of a Big Picture menu, `context-menu-region-<menu>-<item>`: only an
/// end that is one of these words is read.
fn big_picture_menu_row(id: &str) -> Option<&'static str> {
    const ITEMS: &[(&str, &str)] = &[
        ("-download-options", "download_options"),
        ("-launch-or-download", "game_play"),
        ("-add-to-library", "add_to_library"),
        ("-view-achievements", "game_achievements"),
        ("-favorite", "game_favorite"),
        ("-share", "game_share"),
        ("-options", "game_options"),
        ("-uninstall", "game_uninstall"),
        ("-remove-from-library", "game_remove"),
        ("-move-to-paused", "download_pause"),
        ("-cancel", "download_cancel"),
        ("-toggle-seeding", "download_seeding"),
        ("-run-installer", "game_install"),
        ("-select-executable", "game_select_executable"),
        ("-open-folder", "game_open_folder"),
        ("-remove", "game_remove_files"),
        ("-epic-integrations", "integrations_open"),
        ("-update-now", "update_install"),
        ("-open-game", "notification_open"),
        ("-accept-friend-request", "friend_request_accept"),
        ("-refuse-friend-request", "friend_request_refuse"),
        ("-mark-unread", "notifications_mark_read"),
        ("-mark-read", "notifications_mark_read"),
        ("-dismiss", "notification_dismiss"),
        ("-export", "save_export"),
        ("-backup", "save_upload"),
        ("-restore", "save_restore"),
        ("-rename", "save_rename"),
        ("-delete", "save_delete"),
    ];
    let row = id.strip_prefix("context-menu-region-")?;
    if row.starts_with("download-directories-") {
        return Some("settings_downloads_folder");
    }
    if row.starts_with("screenshot-comment-") {
        return Some("comment_menu");
    }
    let name = ITEMS.iter().find(|(item, _)| row.ends_with(item));
    Some(name.map_or("menu_option", |(_, name)| *name))
}

/// `<select>-option-<index>` and the rows of the downloads page
/// (`resume-<index>`).
fn indexed_row(id: &str) -> Option<&'static str> {
    let base = id
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .strip_suffix('-')?;
    if base.len() + 1 == id.len() {
        return None;
    }
    if let Some(select) = base.strip_suffix("-option") {
        return exact(select);
    }
    Some(match base {
        "resume" => "download_resume",
        "pause" => "download_pause",
        "menu" => "download_menu",
        "download" => "download_options",
        "play" => "game_play",
        "close" => "game_close",
        "install" => "game_install",
        "extract" => "game_extract",
        "open-folder" => "game_open_folder",
        "select-exe" => "game_select_executable",
        "verify-stop" | "verify-repair" => "download_verify",
        "page" => "catalogue_page",
        "search-history" | "search-history-remove" => "search_history",
        "search-suggestion" => "search_suggestion",
        "onboarding-dot" => "classics_onboarding",
        _ => return None,
    })
}

/// `vote-<review>-up`: the end says what it does, the review's id in the
/// middle is never looked at.
fn by_end(id: &str) -> Option<&'static str> {
    const ENDS: &[(&str, &str, &str)] = &[
        ("vote-", "-up", "review_upvote"),
        ("vote-", "-down", "review_downvote"),
        // a screenshot's card; the support chat's cards have a number there
        ("card-", "-media", "screenshot_open"),
        ("card-", "-comments", "screenshot_open"),
        ("card-", "-like", "screenshot_like"),
        ("card-", "-author-link", "friend_profile"),
        ("card-", "-game-link", "game_card"),
    ];
    ENDS.iter()
        .find(|(start, end, _)| id.starts_with(start) && id.ends_with(end))
        .map(|(_, _, name)| *name)
}

/// Ids built at run time: what follows the prefix can be a game, a person or a
/// path, and is never looked at. The first match wins.
fn prefixed(id: &str) -> Option<&'static str> {
    PREFIXES
        .iter()
        .find(|(prefix, _)| id.starts_with(prefix))
        .map(|(_, name)| *name)
}

/// Which of the elements that share a button's name an id is: a tab, a
/// category, a section of filters. Like the names, only words written in
/// Hydra's code: an id's own text is compared with them and dropped.
fn detail(id: &str) -> Option<&'static str> {
    exact_detail(id)
        .or_else(|| indexed_detail(id))
        .or_else(|| filter_section(id))
        .or_else(|| {
            let end = DETAILED.iter().find_map(|start| id.strip_prefix(start))?;
            WORDS.iter().copied().find(|word| *word == end)
        })
}

/// The same for an item of a list, `("repack", 3)`: its place, or the tab.
fn item(list: &str, index: usize) -> Option<&'static str> {
    match list {
        "home-category" => crate::pages::home::CATEGORIES.get(index).copied(),
        "lb-scope" => crate::pages::leaderboards::SCOPES.get(index).copied(),
        "home-card" | "catalogue-item" | "catalogue-classic" | "sidebar-row" | "similar"
        | "repack" | "price-offer" => Some(place(index)),
        _ => None,
    }
}

/// The places [`place`] gives a number of their own.
const NUMBERED_PLACES: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
/// The last place of each group after those.
const NEAR_PLACES_END: usize = 20;
const MIDDLE_PLACES_END: usize = 50;
const FAR_PLACES_END: usize = 100;

/// An item's place in its list (`index` starts at 0). The first ten by number,
/// then in groups: a long list would fill the summary.
pub fn place(index: usize) -> &'static str {
    NUMBERED_PLACES.get(index).copied().unwrap_or(match index {
        ..NEAR_PLACES_END => "11_20",
        NEAR_PLACES_END..MIDDLE_PLACES_END => "21_50",
        MIDDLE_PLACES_END..FAR_PLACES_END => "51_100",
        _ => "101_up",
    })
}

/// A dialog, by its element's id: which one a `modal_close` or a
/// `modal_dismiss` (a press outside it, Escape) closed.
pub fn dialog(id: &ElementId) -> Option<&'static str> {
    let ElementId::Name(id) = id else {
        return None;
    };
    Some(match id.as_ref() {
        "whats-new" => "whats_new",
        "catalogue-onboarding" => "recomps_intro",
        "library-classics-onboarding" | "settings-classics-onboarding" => "classics_intro",
        "library-modal" => "library",
        "repacks-modal" => "download_options",
        "download-settings" | "torrent-step" => "download",
        "debrid-info" => "debrid",
        "game-options" => "game_options",
        "playtime-modal" => "playtime",
        "disc-selection" => "disc",
        "epic-install-modal" => "epic_install",
        "epic-save-conflict-modal" | "epic-launch-retry-modal" => "epic_launch",
        "add-source" => "add_source",
        "directory-replacement" => "download_folder",
        "emulator-setup" => "emulator_setup",
        "binary-not-found-modal" => "emulator_missing",
        "retroarch-scan" => "classics_scan",
        "recompilation-settings" => "recomp_settings",
        "recompilation-mod" => "recomp_mod",
        "recompilation-install" => "recomp_install",
        "rom-download-modal" => "rom_download",
        "cloud-panel-modal"
        | "cloud-files-modal"
        | "cloud-confirm-modal"
        | "cloud-approval-modal"
        | "cloud-battery-modal" => "cloud_save",
        "emulation-restore-modal" | "emulation-rename-modal" | "memcard-scan-modal" => {
            "emulation_save"
        }
        "screenshots-modal" => "screenshots",
        "screenshot-manage" => "screenshot",
        "souvenir-sync-cleanup" => "souvenirs",
        "edit-profile" => "edit_profile",
        "crop-image" => "crop",
        "shop-modal" => "shop",
        "feedback-modal" => "feedback",
        "content-report" => "report",
        "confirm-dialog" => "confirm",
        "prompt-dialog" => "prompt",
        _ => return None,
    })
}

/// `<select>-option-<index>` and `search-suggestion-<index>`: the place. A
/// page's number is not kept.
fn indexed_detail(id: &str) -> Option<&'static str> {
    let (base, index) = id.rsplit_once('-')?;
    let index = index.parse::<usize>().ok()?;
    if base == "page" {
        return Some("number");
    }
    (base == "search-suggestion" || base.ends_with("-option")).then(|| place(index))
}

/// The catalogue's checkboxes, `genres-<genre>` (Big Picture:
/// `<modal>:catalogue-filter-checkbox:genres:<genre>`).
fn filter_section(id: &str) -> Option<&'static str> {
    const BIG_PICTURE: &str = ":catalogue-filter-checkbox:";
    let (id, end) = match id.split_once(BIG_PICTURE) {
        Some((_, id)) => (id, ':'),
        None => (id, '-'),
    };
    let (key, _) = id.split_once(end)?;
    catalogue_section(key)
}

/// A section of the catalogue's filters, by its key.
fn catalogue_section(key: &str) -> Option<&'static str> {
    Some(match key {
        "genres" => "genres",
        "tags" => "tags",
        "downloadSourceIds" => "sources",
        "developers" => "developers",
        "publishers" => "publishers",
        "platforms" => "platforms",
        _ => return None,
    })
}

/// The search field of a section of the catalogue's filters.
pub fn catalogue_field(key: &str) -> &'static str {
    match catalogue_section(key) {
        Some("genres") => "filter_genres",
        Some("tags") => "filter_tags",
        Some("sources") => "filter_sources",
        Some("developers") => "filter_developers",
        Some("publishers") => "filter_publishers",
        Some("platforms") => "filter_platforms",
        _ => OTHER,
    }
}

/// Ids whose end is one of [`WORDS`]. The first match wins.
const DETAILED: &[&str] = &[
    "settings-cat-",
    "tabs-item-settings-page-tabs-",
    "options-",
    "sidebar-modal-game-settings-tab-",
    "sidebar-modal-home-game-settings-tab-",
    "sidebar-modal-library-game-settings-tab-",
    "sidebar-modal-sidebar-game-settings-tab-",
    "sidebar-modal-catalogue-filters-tab-",
    "profile-tab-",
    "section-header-",
    "game-sidebar-",
    "asset-tab-",
    "shop-tab-",
    "detail-tab-",
    "recomp-tab-",
    "recomp-section-header-",
    "feedback-kind-",
    "library-filters-tab-",
    "library.view_",
    "sort-library.",
    "filter-sort-",
    "filter-category-",
    "filter-source-",
    "filter-platform-",
    "source-",
    "platform-",
    "console-emulator-",
    "console-",
    "lb-scope-",
    "lb-period-",
    "lb-metric-",
    "side-metric:",
    "mine-row-",
    // the catalogue and the library
    "mode-",
    "catalogue-mode-",
    "cat-",
    "search-shop-",
    // the game page
    "shots-tab-",
    "sort-",
    // notifications
    "tab-",
    // image crop
    "crop-",
    // settings
    "screenshots-",
    "account-update-",
];

const WORDS: &[&str] = &[
    // settings
    "general",
    "downloads",
    "download_sources",
    "hosters",
    "notifications",
    "content_gameplay",
    "screenshots",
    "big_picture",
    "integrations",
    "compatibility",
    "account_privacy",
    "developer",
    "emulation",
    "email",
    "password",
    "gamepad",
    "sound",
    "toast",
    "visibility",
    // a game's options
    "assets",
    "cloud",
    "hydra_cloud",
    "hydra_cloud_legacy",
    "danger_zone",
    "launch",
    "customization",
    "icon",
    "logo",
    "hero",
    "grid",
    // the game page's side sections
    "achievements",
    "controller",
    "hltb",
    "language",
    "launchbox",
    "leaderboard",
    "pcversions",
    "protondb",
    "requirements",
    "stats",
    // a game's screenshots and reviews
    "mine",
    "community",
    "date",
    "score",
    "votes",
    // notifications
    "unread",
    // image crop
    "rotate",
    "reset",
    // the filters
    "genres",
    "tags",
    "publishers",
    "developers",
    "platforms",
    "selected",
    // the library
    "all",
    "pc",
    "moderns",
    "classics",
    "favorites",
    "completed",
    "compact",
    "large",
    "list",
    "sort_title_asc",
    "sort_title_desc",
    "recently_played",
    "sort_most_played",
    "sort_achievements",
    "sort_installed_first",
    "sort_custom",
    "steam",
    "epic",
    "custom",
    "modern",
    // the profile
    "library",
    "reviews",
    "souvenirs",
    "missions",
    // leaderboards
    "friends",
    "global",
    "week",
    "playtime",
    "games",
    "sessions",
    "streak",
    // the shop
    "animated",
    "simple",
    // emulators and their systems
    "emulator",
    "saves",
    "dolphin",
    "gamecube",
    "gb",
    "gba",
    "gbc",
    "n64",
    "nes",
    "ps1",
    "ps2",
    "ps3",
    "ps4",
    "psp",
    "retroarch",
    "snes",
    "wii",
    // recompilations
    "mods",
    "readme",
    "releases",
    // feedback
    "bug",
    "feature",
    "other",
];

fn exact_detail(id: &str) -> Option<&'static str> {
    Some(match id {
        // the catalogue
        "filter-chip" | "filter-chip-x" => "chip",
        "proton-tier" => "protondb",
        "recomp-toggle" => "recompiled",
        "release-year-slider" | "release-year-thumb" | "release-section" => "release_year",
        "proton-section" => "protondb",
        "page-first" => "first",
        "page-prev" => "previous",
        "page-next" => "next",
        "page-last" | "page-last-number" => "last",
        "page-jump" | "page-jump-open" => "jump",
        // the library
        "installed-only" => "installed",
        "clear-filters" => "clear",
        "collection-hidden" => "hidden",
        "reset-custom-order" => "reset_order",
        "library-filters-grid-view-button" => "grid",
        "library-filters-list-view-button" => "list",
        "scan-auto" => "auto",
        "scan-manual" => "manual",
        // the game page and the media of What's New
        "gallery-prev" | "gallery-next" | "lightbox-prev" | "lightbox-next" | "similar-prev"
        | "similar-next" | "media-viewer-prev" | "media-viewer-next" => "arrows",
        "gallery-thumb" | "gallery-bar-thumb" | "film-thumb" | "bp-game-media-dot" => "thumbnail",
        "gallery-viewport" => "open",
        "desc-image" => "description",
        "gallery-fullscreen"
        | "video-fullscreen"
        | "whats-new-fullscreen"
        | "lightbox-corner"
        | "lightbox-exit-fullscreen" => "fullscreen",
        "video-big-play" | "video-play" => "play",
        "video-mute" | "video-volume" | "video-volume-slider" => "volume",
        "video-quality" | "video-quality-option" => "quality",
        "video-progress" => "seek",
        "lightbox"
        | "lightbox-backdrop"
        | "lightbox-close"
        | "whats-new-viewer"
        | "whats-new-viewer-close" => "close",
        "shots-load-more" => "more",
        "shots-sort" => "sort",
        "shots-hide-spoilers" => "spoilers",
        "shots-proceed" => "proceed",
        "shots-go-settings" => "settings",
        "game-my-screenshots-view-all" => "all",
        "req-min" => "minimum",
        "req-rec" => "recommended",
        "see-all-achievements" => "all",
        // achievements
        "achievements-sort" => "sort",
        "achievements-status" => "status",
        "achievements-compare-filter" => "compare",
        // the profile
        "profile-platform" => "platform",
        "profile-sort" => "sort",
        "profile-screenshot-game" | "profile-screenshots-filter" => "screenshots_game",
        "profile-screenshot-sort" | "profile-screenshots-sort" => "screenshots_sort",
        "souvenir-grouping" => "souvenirs_grouping",
        "souvenir-sort" => "souvenirs_sort",
        // leaderboards
        "side-stats" => "stats",
        "lb-go-closest" => "closest",
        "friends-more" => "friends",
        "badges-more" => "badges",
        // an emulator's tabs
        "detail-tab-rom-folders" => "rom_folders",
        "detail-tab-memory-cards" => "memory_cards",
        // recompilations: the mods and the rest under one name
        "release-rail-item" => "releases",
        "recomp-mod-prev" | "recomp-mod-next" => "mod_media",
        "recomp-mod-page" => "mod_page",
        "recomp-mod-manage" => "mods_manage",
        "recomp-mods-more" => "mods_more",
        "recomp-mods-retry" => "mods_retry",
        "recomp-readme-toggle" => "readme",
        // What's New
        "whats-new-pill-reaction" => "bar",
        "whats-new-video" => "video",
        "whats-new-cover" | "whats-new-picture" => "picture",
        // image crop
        "crop-zoom-in" | "crop-zoom-out" | "crop-slider" => "zoom",
        // settings that share a name
        "settings-position" | "notifications-appearance-position-select" => "position",
        "settings-notification-sound" | "notifications-appearance-sound-select" => "sound",
        "settings-notification-sound-preview" | "notifications-appearance-sound-preview" => {
            "sound_preview"
        }
        "settings-test-notification" | "notifications-appearance-test-button" => "test",
        "volume-slider" | "notifications-appearance-volume" => "volume",
        "screenshots-hide-community" => "hide_community",
        "settings-profile-visibility" => "profile",
        "settings-souvenirs-visibility" => "souvenirs",
        "settings-screenshots-visibility" => "screenshots",
        "settings-comments-policy" => "comments",
        "account-gifts" => "gifts",
        "account-two-factor" => "two_factor",
        "check-downloadNotificationsEnabled" | "download-notifications-enabled" => "downloads",
        "check-repackUpdatesNotificationsEnabled" | "repack-updates-notifications-enabled" => {
            "game_updates"
        }
        "check-friendRequestNotificationsEnabled" | "friend-request-notifications-enabled" => {
            "friend_requests"
        }
        "check-friendStartGameNotificationsEnabled" | "friend-start-game-notifications-enabled" => {
            "friend_games"
        }
        "check-chatMessageNotificationsEnabled" => "chat",
        "check-achievementNotificationsEnabled" | "achievement-notifications-enabled" => {
            "achievements"
        }
        "hinted-platinumAnimationEnabled" | "platinum-animation-enabled" => "platinum_animation",
        "hinted-allowLeaderboardNotifications" => "leaderboards",
        "hinted-leaderboardSlamEnabled" => "leaderboards_slam",
        "big-picture-guide-button" => "guide_button",
        "big-picture-on-controller-connect-select" => "controller_connect",
        "enable-big-picture-sounds" => "sounds",
        "enable-virtual-keyboard" => "virtual_keyboard",
        "enable-diagnostics" => "diagnostics",
        "autoplay-game-trailers" => "autoplay_trailers",
        "create-start-menu-shortcut" => "start_menu_shortcut",
        _ => return None,
    })
}

/// What a menu's item (a context menu's or a dropdown's) does.
pub fn menu_item(item: &str) -> &'static str {
    match item {
        "play" => "game_play",
        "pause" => "download_pause",
        "resume" => "download_resume",
        "cancel" => "download_cancel",
        "stop-seeding" | "resume-seeding" => "download_seeding",
        "verify-files" | "stop-verifying" | "repair-files" => "download_verify",
        "move-up" | "move-down" => "download_move",
        "run-installer" => "game_install",
        "select-executable" => "game_select_executable",
        "extract" => "game_extract",
        "delete" | "remove-files" => "game_remove_files",
        "favorite" => "game_favorite",
        "pin-game" => "game_pin",
        "hide-game" | "conceal-game" => "game_hide",
        "customize" => "game_customize",
        "manage" | "properties" => "game_options",
        "open-folder" => "game_open_folder",
        "download-options" => "download_options",
        "download-location" => "download_folder",
        "desktop-shortcut" | "steam-shortcut" => "game_shortcut",
        "remove-library" => "game_remove",
        "uninstall" => "game_uninstall",
        "collection" | "collection-create" | "collection-loading" => "game_collection",
        // a collection's own id
        _ if item.starts_with("collection-") => "game_collection",
        "rename-collection" | "delete-collection" => "collection_edit",
        "update" => "recompilation_update",
        "change-rom" => "recompilation_rom",
        "integrations" => "integrations_open",
        "export" => "save_export",
        "backup" => "save_upload",
        "restore" => "save_restore",
        "rename" => "save_rename",
        _ => "menu_option",
    }
}

/// Ids that are always the same, and the names of lists.
fn exact(id: &str) -> Option<&'static str> {
    Some(match id {
        // ---- sidebar, title bar, search ----
        "home" | "big-picture-sidebar-home" => "nav_home",
        "catalogue" | "big-picture-sidebar-catalogue" => "nav_catalogue",
        "library" | "big-picture-sidebar-library" => "nav_library",
        "downloads"
        | "hero-download-link"
        | "hero-epic-updating"
        | "big-picture-sidebar-downloads" => "nav_downloads",
        "leaderboards" => "nav_leaderboards",
        "settings" | "big-picture-sidebar-settings" => "nav_settings",
        "menu-notifications" | "big-picture-sidebar-notifications" => "nav_notifications",
        "menu-profile" | "big-picture-sidebar-profile" => "nav_profile",
        "menu-friends" => "friends_toggle",
        "profile" => "account_menu",
        "menu-sign-out" | "profile-sign-out" | "gate-sign-out" | "profile-hero-sign-out" => {
            "sign_out"
        }
        "gate-sign-in" | "lb-sign-in" | "comments-sign-in" => "sign_in",
        "gate-learn" | "gate-learn-primary" => "cloud_open",
        "gate-retry" => "gate_retry",
        "back" => "nav_back",
        "forward" => "nav_forward",
        "sidebar-row" => "sidebar_game",
        "big-picture-sidebar-library-search" => "sidebar_search",
        "title-bar-big-picture" | "controller-offer-open" => "big_picture_open",
        "title-bar-feedback" => "feedback_open",
        "feedback-send" => "feedback_send",
        "feedback-attach" => "feedback_attach",
        "feedback-back" | "feedback-change" | "feedback-again" | "feedback-close" => {
            "feedback_step"
        }
        "minimize" | "gate-minimize" | "error-fallback-minimize" | "friends-min" | "chat-min" => {
            "window_minimize"
        }
        "maximize" | "gate-maximize" | "error-fallback-maximize" => "window_maximize",
        "close" | "gate-close" | "error-fallback-close" => "window_close",
        "friends-close" => "friends_close",
        "update-indicator" | "update-callout-restart" => "update_install",
        "update-callout-later" => "update_later",
        "controller-offer-later" | "controller-offer-never" => "big_picture_offer_close",
        "menu-support" => "support_open",
        "decky" => "decky_install",
        "search-field" | "header-search-trigger" | "header-search-input" => "search_open",
        "search-clear"
        | "search-clear-history"
        | "sidebar-filter-clear"
        | "chat-search-clear"
        | "friends-field-clear" => "search_clear",
        "search-shop-pc" | "search-shop-classics" => "search_mode",

        // ---- What's New, the Recap's pop-up ----
        "whats-new-pill-comments" => "whats_new_comments",
        "whats-new-video"
        | "whats-new-cover"
        | "whats-new-picture"
        | "whats-new-fullscreen"
        | "whats-new-viewer"
        | "whats-new-viewer-close" => "whats_new_media",
        "whats-new-read-more" => "whats_new_read_more",
        "whats-new-website" => "whats_new_website",
        "whats-new-reaction" | "whats-new-pill-reaction" => "whats_new_reaction",
        "whats-new-comment" | "whats-new-reply-send" => "whats_new_comment",
        "whats-new-reply-cancel" => "whats_new_reply",
        "recap-takeover-go" => "recap_open",
        "recap-takeover-later" => "recap_later",
        "recap-takeover-close" => "recap_close",

        // ---- anywhere: something didn't load ----
        "whats-new-retry"
        | "retry-catalogue-page"
        | "retry-hidden-games"
        | "retry-notifications"
        | "mine-retry"
        | "friends-retry"
        | "activity-retry"
        | "badges-retry"
        | "lb-retry"
        | "torrent-retry"
        | "comments-retry"
        | "mine-partial-retry"
        | "shots-load-error-retry"
        | "shots-mine-retry"
        | "web-profile-retry"
        | "pr-builds-retry"
        | "screenshot-viewer-load-retry" => "retry",

        // ---- home ----
        "home-hero" | "home-hero-open-game-page" => "home_hero",
        "home-category" => "home_tab",
        "home-surprise" => "home_surprise",
        "home-card" => "game_card",

        // ---- catalogue ----
        "catalogue-item" | "catalogue-classic" => "game_card",
        "catalogue-plus" | "hero-add" | "home-hero-add-to-library" => "add_to_library",
        "mode-modern" | "mode-classics" | "catalogue-mode-modern" | "catalogue-mode-classics" => {
            "catalogue_mode"
        }
        "catalogue-filters-button" | "catalogue-hidden-filters-button" => "catalogue_filters",
        "filter-chip"
        | "filter-chip-x"
        | "proton-tier"
        | "recomp-toggle"
        | "release-year-slider"
        | "release-year-thumb" => "catalogue_filter",
        "genres-section"
        | "tags-section"
        | "downloadSourceIds-section"
        | "developers-section"
        | "publishers-section"
        | "platforms-section"
        | "release-section"
        | "proton-section" => "catalogue_filter_section",
        "genres-clear"
        | "tags-clear"
        | "downloadSourceIds-clear"
        | "developers-clear"
        | "publishers-clear"
        | "platforms-clear" => "catalogue_clear_filters",
        "catalogue-clear-all"
        | "release-clear"
        | "catalogue-clear-filters"
        | "catalogue-filters-clear-selected" => "catalogue_clear_filters",
        "catalogue-sort" | "catalogue-sort-select" => "catalogue_sort",
        "page-first" | "page-prev" | "page-next" | "page-last" | "page-last-number"
        | "page-jump" | "page-jump-open" => "catalogue_page",

        // ---- library ----
        "cat-all" | "cat-pc" | "cat-classics" => "library_category",
        "library-filters-search-input" => "library_search",
        "reset-custom-order"
        | "library-filters-sort-select"
        | "library-filters-grid-view-button"
        | "library-filters-list-view-button" => "library_display",
        "installed-only"
        | "clear-filters"
        | "collection-hidden"
        | "library-filters-filter-select" => "library_filters",
        "collection-create" => "library_new_collection",
        "add-game" => "library_add_game",
        "custom-add" => "library_add_game_confirm",
        "custom-cancel" => "library_add_game_cancel",
        "custom-browse" => "library_add_game_browse",
        "scan" => "library_scan",
        "scan-start" | "scan-again" => "library_scan_start",
        "scan-auto" | "scan-manual" => "library_scan_mode",
        "scan-confirm" | "scan-add-to-library" => "library_scan_confirm",
        "scan-unmatched-header" => "library_scan_choice",
        "scan-cancel" | "scan-close" | "scan-skip" => "library_scan_close",
        "scan-add-folder" | "scan-folder-remove" => "library_scan_folder",
        "scan-continue" | "scan-background" | "classics-scan-indicator" => "classics_scan",

        // ---- game page ----
        "hero-play"
        | "recomp-play"
        | "recomp-done-play"
        | "game-hero-primary-action"
        | "library-hero-launch-button"
        | "lb-play" => "game_play",
        "hero-close" | "recomp-close" => "game_close",
        "hero-favorite" | "game-hero-toggle-favorite" | "library-hero-favorite-button" => {
            "game_favorite"
        }
        "hero-pin" => "game_pin",
        "hero-options" | "game-hero-open-settings" | "library-hero-open-settings-button" => {
            "game_options"
        }
        "hero-edit" => "game_customize",
        "hero-download"
        | "hero-download-options"
        | "options-download-options"
        | "game-hero-download-options"
        | "home-hero-download" => "download_options",
        "hero-install" => "game_install",
        "hero-extract" => "game_extract",
        "hero-select-executable"
        | "options-select-exe"
        | "cloud-select-executable"
        | "game-launch-settings-exec-path-select"
        | "game-launch-settings-empty-add-executable" => "game_select_executable",
        "hero-transfer" | "transfer-start" => "game_transfer",
        "transfer-browse" | "transfer-clear" | "drive-card" => "game_transfer_folder",
        "transfer-cancel" => "game_transfer_cancel",
        "hero-cloud" | "hero-emulation-cloud" | "recomp-cloud" | "game-hero-open-cloud-save" => {
            "cloud_save_open"
        }
        "hero-epic-resume" => "epic_resume",
        "hero-epic-update" => "epic_update",
        "hero-epic-play-anyway" | "epic-play-offline" | "epic-play-local-saves" => {
            "epic_play_anyway"
        }
        "gallery-fullscreen"
        | "gallery-prev"
        | "gallery-next"
        | "gallery-thumb"
        | "gallery-bar-thumb"
        | "gallery-viewport"
        | "film-thumb"
        | "desc-image"
        | "video-big-play"
        | "video-play"
        | "video-fullscreen"
        | "video-mute"
        | "video-volume"
        | "video-volume-slider"
        | "video-quality"
        | "video-quality-option"
        | "video-progress"
        | "lightbox"
        | "lightbox-backdrop"
        | "lightbox-close"
        | "lightbox-prev"
        | "lightbox-next"
        | "lightbox-corner"
        | "lightbox-exit-fullscreen"
        | "bp-game-media-dot" => "game_media",
        "similar" | "similar-prev" | "similar-next" => "game_similar",
        "description-toggle" => "game_description",
        "achievements-not-sync"
        | "see-all-achievements"
        | "game-sidebar-achievements"
        | "achievements-logo"
        | "game-achievements-search"
        | "game-achievements-sort"
        | "game-achievements-status" => "game_achievements",
        "lb-see-all" => "game_ranking",
        "req-min" | "req-rec" | "game-sidebar-requirements" => "game_requirements",
        "protondb-link" | "game-sidebar-protondb" => "game_protondb",
        "game-my-screenshots-view-all"
        | "shots-tab-mine"
        | "shots-tab-community"
        | "shots-load-more"
        | "shots-sort"
        | "shots-hide-spoilers"
        | "shots-proceed"
        | "shots-go-settings" => "game_screenshots",
        "playtime-update" | "options-update-playtime" => "game_playtime_edit",
        "port-tip-close" | "port-tip-got-it" => "game_tip_close",
        "price-offer" => "price_offer",
        "game-randomizer" => "game_randomizer",
        "custom-game-unlisted" | "custom-game-change" => "custom_game_match",

        // ---- download options ----
        "repack" => "download_option",
        "repack-steam" | "download-game-modal-steam-option" => "download_option_steam",
        "repack-epic" | "download-game-modal-epic-option" => "download_option_epic",
        "repack-instant-gaming" => "download_option_instant_gaming",
        "repack-source"
        | "repack-source-check"
        | "repacks-filter-toggle"
        | "download-game-modal-search"
        | "download-game-modal-clear-search"
        | "download-game-modal-sort-select" => "download_filter",
        "repacks-add-source" | "sources-add" | "download-game-modal-empty-state-settings" => {
            "source_add"
        }
        "downloader" | "download-game-modal-downloader" => "download_hoster",
        "select-files" | "toggle" | "torrent-row" | "torrent-select-all" | "torrent-sort" => {
            "download_files"
        }
        "download-path-field"
        | "download-path-change"
        | "download-path-error"
        | "download-settings-link"
        | "options-download-location" => "download_folder",
        "download-extract"
        | "download-delete-archives"
        | "download-game-modal-automatic-extract"
        | "download-game-modal-delete-archive" => "download_toggle",
        "download-start" | "torrent-download" | "download-game-modal-start" => "download_start",
        "debrid-create-account" | "debrid-go-to-settings" => "download_debrid",
        "epic-install-submit"
        | "epic-install-retry"
        | "epic-install-download"
        | "epic-install-add-to-queue" => "epic_install",
        "epic-install-path" | "epic-install-select-folder" | "epic-install-settings-link" => {
            "epic_install_folder"
        }
        "epic-install-build"
        | "epic-extras-header"
        | "epic-extras-all"
        | "epic-extra-name"
        | "epic-install-extras-all" => "epic_install_option",
        "epic-install-integrations" | "epic-cloud-integrations" => "integrations_open",

        // ---- downloads ----
        "hero-pause" => "download_pause",
        "hero-resume" => "download_resume",
        "hero-cancel" | "downloads-hero-cancel-button" => "download_cancel",
        "downloads-hero-pause-resume-button" => "download_pause_resume",
        "hero-logo" | "download-thumb" | "download-title" | "downloads-hero-main" => {
            "download_open_game"
        }

        // ---- game options ----
        "options-general"
        | "options-assets"
        | "options-cloud"
        | "options-hydra_cloud"
        | "options-compatibility"
        | "options-downloads"
        | "options-danger_zone" => "game_options_category",
        "options-exe-clear" | "game-launch-settings-exec-path-clear" => "game_clear_executable",
        "options-exe-folder" | "options-save-folder" => "game_open_folder",
        "options-shortcut-desktop"
        | "options-shortcut-steam"
        | "options-shortcut-start-menu"
        | "game-launch-settings-shortcut-desktop"
        | "game-launch-settings-shortcut-steam"
        | "game-launch-settings-shortcut-start-menu" => "game_shortcut",
        "options-hydra-tracking"
        | "options-overlay"
        | "options-tracking-add"
        | "options-achievement-hook"
        | "game-launch-settings-hydra-playtime" => "game_options_toggle",
        "options-title-clear" => "game_rename",
        "options-launch-clear" | "game-launch-settings-options-clear" => "game_launch_options",
        "options-remove" => "game_remove",
        "options-remove-files" => "game_remove_files",
        "options-reset-playtime" | "playtime-reset" => "game_reset_playtime",
        "options-reset-achievements" => "game_reset_achievements",
        "game-launch-settings-port-uninstall" => "game_uninstall",
        "disc" | "disc-launch" | "disc-selection-modal-launch" => "game_disc_launch",
        "disc-field-trigger"
        | "disc-field-add"
        | "disc-field-add-disc"
        | "disc-field-add-executable"
        | "disc-field-add-folder"
        | "disc-field-open"
        | "disc-field-remove"
        | "disc-field-apply-update"
        | "disc-field-apply-dlc"
        | "disc-field-dont-ask"
        | "disc-dont-ask"
        | "disc-selection-modal-dont-ask"
        | "game-launch-settings-add-disc-executable"
        | "game-launch-settings-add-disc-file" => "game_discs",
        "asset-reload" | "asset-preview-frame" | "asset-classics-settings" => "game_asset",

        // ---- cloud saves ----
        "cloud-action" | "cloud-action-syncing" | "big-picture-cloud-save-primary-action" => {
            "cloud_save_sync"
        }
        "cloud-keep-local" | "epic-cloud-use-local" | "big-picture-cloud-save-keep-local" => {
            "cloud_save_keep_local"
        }
        "cloud-keep-remote" | "epic-cloud-use-remote" | "big-picture-cloud-save-use-cloud" => {
            "cloud_save_keep_cloud"
        }
        "cloud-switch" | "epic-cloud-switch" | "big-picture-cloud-save-toggle" => {
            "cloud_save_toggle"
        }
        "cloud-files-check"
        | "cloud-files-add"
        | "cloud-files-delete"
        | "cloud-files-retry"
        | "cloud-files-retry-link"
        | "cloud-only-changed" => "cloud_save_files",
        "cloud-approval-file"
        | "cloud-approval-folder"
        | "cloud-approval-confirm"
        | "cloud-destination"
        | "cloud-destination-remove"
        | "cloud-destination-pending"
        | "cloud-approval-summary"
        | "cloud-choose-save-folder"
        | "custom-game-choose-save-folder"
        | "custom-path-rebind"
        | "big-picture-cloud-save-path-select"
        | "big-picture-cloud-save-path-confirm" => "cloud_save_folder",
        "cloud-emulator-config" | "cloud-retroarch-config" | "cloud-disc-identity" => {
            "cloud_save_setup"
        }
        "epic-cloud-sync" | "epic-cloud-retry" => "epic_cloud_sync",
        "epic-cloud-folder" | "epic-cloud-folder-pick" => "epic_cloud_folder",
        "game-emu-refresh"
        | "cloud-refresh"
        | "local-saves-refresh"
        | "emulation-detail-cloud-refresh" => "save_refresh",
        "emu-restore-confirm"
        | "emu-restore-pick"
        | "emulation-cloud-restore-confirm"
        | "emulation-cloud-restore-pick-button" => "save_restore",
        "emulation-rename-save" | "emulation-cloud-rename-confirm" => "save_rename",
        "game-emu-add-card"
        | "emulation-detail-memory-cards-detect"
        | "emulation-detail-memory-cards-pick" => "memory_card",

        // ---- reviews ----
        "review-submit" => "review_submit",
        "review-star" => "review_star",
        "review-reply" | "reply-post" => "review_reply",
        "reply-cancel" => "review_reply_cancel",
        "reply-delete" | "review-delete" => "review_delete",
        "reviews-more" | "game-comments-load-more" => "review_load_more",
        "sort-date" | "sort-score" | "sort-votes" => "review_sort",
        "prompt-yes" => "review_prompt_accept",
        "prompt-later" => "review_prompt_later",
        "review-avatar" | "review-name" | "reply-avatar" | "reply-name" => "review_author",
        "review-original" | "review-expand" | "thread-line" => "review_expand",
        "review-game" => "game_card",

        // ---- profile, friends ----
        "profile-tab" => "profile_tab",
        "profile-edit" => "profile_edit",
        "edit-save" => "profile_edit_save",
        "edit-avatar" | "profile-avatar" => "profile_avatar",
        "profile-banner-button" => "profile_banner",
        "profile-gift" => "profile_gift",
        "profile-shop" | "gamification-coins-pill" => "shop_open",
        "gamification-level-pill" => "profile_level",
        "profile-copy-code" | "copy-my-code" | "friends-own-code" | "user-profile-friend-code" => {
            "profile_copy_code"
        }
        "user-profile-notification" => "nav_notifications",
        "profile-badges-all" => "profile_badges",
        "profile-friends-all" | "all-friends-more" | "profile-friends-view-all" => {
            "profile_friends"
        }
        "profile-report" | "profile-report-submit" => "profile_report",
        "profile-recent" | "profile-current-game" | "profile-current-game-hidden" => "game_card",
        "profile-platform"
        | "profile-sort"
        | "profile-screenshot-game"
        | "profile-screenshot-sort"
        | "souvenir-grouping"
        | "souvenir-sort"
        | "profile-screenshots-filter"
        | "profile-screenshots-sort" => "profile_sort",
        "profile-screenshots-retry"
        | "profile-screenshots-more-retry"
        | "profile-screenshots-load-more-retry" => "profile_tab_retry",
        "profile-section" => "profile_section",
        "profile-add" | "add-friend-send" | "friends-send" => "friend_request_send",
        "profile-accept" => "friend_request_accept",
        "profile-ignore" => "friend_request_refuse",
        "profile-cancel" | "sent-cancel" => "friend_request_cancel",
        "profile-undo" => "friend_remove",
        "profile-block" => "friend_block",
        "unblock" => "friend_unblock",
        "add-friend-see"
        | "friends-see-profile"
        | "friends-own-name"
        | "friends-own-avatar"
        | "chat-header-profile"
        | "cloud-gift-sender" => "friend_profile",
        "friends-add-toggle"
        | "friends-add-toggle-on"
        | "lb-find-friends"
        | "friends-find"
        | "profile-section-action" => "friend_add",
        "souvenir-close" => "souvenir_close",
        "lightbox-like" => "souvenir_like",
        "lightbox-game" => "souvenir_game",
        "lightbox-visibility" | "souvenirs-settings" | "souvenirs-privacy-dismiss" => {
            "souvenir_visibility"
        }
        "lightbox-delete" | "lightbox-report" => "souvenir_manage",
        "souvenir-sync-retry" | "profile-souvenir-sync-retry" => "souvenir_sync",
        "souvenir-sync-cleanup"
        | "souvenir-sync-cleanup-confirm"
        | "profile-souvenir-sync-cleanup" => "souvenir_cleanup",
        "compare-toggle" => "achievements_compare",
        "achievements-sort" | "achievements-status" | "achievements-compare-filter" => {
            "achievements_filter"
        }
        "lightbox-others" => "achievement_others",
        "avatar-viewer" | "avatar-viewer-close" => "profile_avatar",
        "profile-streak-pill" => "profile_streak",
        "review-up" => "review_upvote",
        "review-down" => "review_downvote",
        "screenshot-manage-save" => "screenshot_save",
        "screenshot-manage-cancel" => "screenshot_cancel",
        "viewer-close" | "viewer-backdrop" | "viewer-state-close" => "screenshot_close",
        "viewer-prev" | "viewer-next" => "screenshot_browse",
        "viewer-corner" | "viewer-exit-fullscreen" => "screenshot_fullscreen",
        "viewer-reveal" | "screenshot-viewer-reveal" => "screenshot_reveal",
        "comments-more" => "comments_load_more",

        // ---- chat ----
        "chat-send" => "chat_send",
        "chat-emoji" | "reaction-more" | "emoji-cell" => "chat_emoji",
        "chat-add-images" => "chat_image",
        "chat-close" => "chat_close",
        "chat-new" | "chat-picker-back" => "chat_new",
        "chat-game-link" => "chat_game",
        "chat-notification-settings" => "chat_settings",
        "chat-retry" => "chat_retry",
        "chat-cancel-reply" | "chat-reply-banner" => "chat_reply",
        "chat-attach" => "chat_attach",
        "chat-jump" => "chat_jump",
        "chat-lightbox" | "chat-lightbox-close" => "chat_image",
        "support-solve" => "support_solve",
        "leaving-open" | "leaving-back" | "leaving-trust" => "chat_link",
        "report-send" | "report-cancel" => "chat_report",

        // ---- notifications ----
        "tab-all" | "tab-unread" => "notifications_filter",
        "mark-all-read" => "notifications_mark_read",
        "clear-all" => "notifications_clear",
        "load-more" => "notifications_load_more",

        // ---- leaderboards, shop ----
        "lb-scope" => "leaderboards_option",
        "side-stats" | "lb-go-closest" => "leaderboards_board",
        "lb-full-ranking" | "friends-more" | "badges-more" => "leaderboards_load_more",
        "leaderboard-slam-view" | "leaderboard-toast" => "leaderboards_notification_open",
        "leaderboard-slam-close" => "leaderboards_notification_close",
        "shop-featured-buy" | "shop-modal-buy" => "shop_buy",
        "shop-featured-equip" | "shop-featured-remove" | "shop-modal-equip" => "shop_equip",
        "shop-hide-owned" => "shop_filter",
        "shop-modal-close" => "shop_close",
        "shop-modal-missions" => "shop_missions",
        "level-up-continue" => "level_up_continue",

        // ---- Hydra Cloud ----
        "asset-subscription"
        | "cloud-stats-link"
        | "cloud-locked-learn-more"
        | "game-emu-learn-more"
        | "souvenirs-cloud"
        | "souvenirs-paywall"
        | "souvenirs-locked"
        | "earned-points" => "cloud_open",
        "hydra-cloud-learn-more"
        | "account-checkout"
        | "account-privacy-hydra-cloud"
        | "custom-game-renew" => "cloud_checkout",
        "hydra-cloud-close" => "cloud_close",
        "cloud-gift-accept" => "cloud_gift_accept",
        "cloud-gift-later" => "cloud_gift_later",

        // ---- settings ----
        "settings-change-path" | "download-directories-add-button" => "settings_downloads_folder",
        "settings-language" | "language-section-button" | "language-section-contribute" => {
            "settings_language"
        }
        "settings-network" => "settings_network",
        "settings-rendering" => "settings_rendering",
        "settings-position"
        | "settings-notification-sound"
        | "settings-notification-sound-preview"
        | "settings-test-notification"
        | "volume-slider"
        | "notifications-appearance-position-select"
        | "notifications-appearance-sound-select"
        | "notifications-appearance-sound-preview"
        | "notifications-appearance-volume"
        | "notifications-appearance-test-button" => "settings_achievement_notification",
        "settings-change-screenshots"
        | "settings-reset-screenshots"
        | "settings-open-screenshots"
        | "screenshots-folder-change"
        | "screenshots-folder-reset"
        | "screenshots-folder-open"
        | "content-change-screenshots-directory"
        | "content-open-screenshots-directory"
        | "content-reset-screenshots-directory" => "settings_screenshots_folder",
        "screenshots-hotkey-reset"
        | "screenshots-keycap"
        | "screenshots-combo-add"
        | "screenshots-combo-reset"
        | "screenshots-combo-0"
        | "screenshots-combo-1"
        | "screenshots-combo-2"
        | "screenshots-combo-3" => "settings_screenshots_hotkey",
        "screenshots-enabled" => "settings_screenshots",
        "screenshots-gamepad"
        | "screenshots-sound"
        | "screenshots-toast"
        | "screenshots-hide-community"
        | "screenshots-visibility" => "settings_screenshots_option",
        "settings-profile-visibility"
        | "settings-souvenirs-visibility"
        | "settings-screenshots-visibility"
        | "settings-comments-policy"
        | "account-gifts"
        | "edit-privacy-settings" => "settings_privacy",
        "account-update-email" | "account-update-password" | "account-two-factor" => {
            "settings_account"
        }
        "settings-prefix-change" | "settings-prefix-clear" => "settings_wine_prefix",
        "settings-common-redist" | "compatibility-common-redist" => "settings_common_redist",
        "check-usageAnalytics" | "hinted-usageAnalytics" | "usage-analytics" => {
            "settings_usage_data"
        }
        "check-runAtStartup" | "launch-with-system" => "settings_start_with_system",
        "check-startMinimized" | "launch-minimized" => "settings_start_minimized",
        "check-preferQuitInsteadOfHiding" => "settings_quit_on_close",
        "check-hideToTrayOnGameStart" => "settings_hide_on_game_start",
        "check-launchToLibraryPage" | "launch-to-library-page" => "settings_start_in_library",
        "check-openFriendsWindowOnStartup" => "settings_friends_on_startup",
        "hinted-useNativeWindowDecorations" => "settings_native_frame",
        "launch-in-big-picture" | "check-launchInBigPicture" => "settings_start_in_big_picture",
        "check-seedAfterDownloadComplete" => "settings_seeding",
        "check-extractFilesByDefault" => "settings_extract",
        "check-deleteArchiveFilesAfterExtractionByDefault" => "settings_delete_archives",
        "check-showDownloadSpeedInMegabytes" => "settings_speed_unit",
        "check-enableSteamAchievements" | "enable-steam-achievements" => {
            "settings_steam_achievements"
        }
        "check-enableGogAchievements" | "enable-gog-achievements" => "settings_gog_achievements",
        "check-enableAchievementSouvenirs" => "settings_souvenirs",
        "check-downloadNotificationsEnabled"
        | "check-repackUpdatesNotificationsEnabled"
        | "check-friendRequestNotificationsEnabled"
        | "check-friendStartGameNotificationsEnabled"
        | "check-chatMessageNotificationsEnabled"
        | "check-achievementNotificationsEnabled"
        | "hinted-allowLeaderboardNotifications"
        | "hinted-leaderboardSlamEnabled"
        | "hinted-platinumAnimationEnabled"
        | "platinum-animation-enabled"
        | "download-notifications-enabled"
        | "friend-request-notifications-enabled"
        | "friend-start-game-notifications-enabled"
        | "achievement-notifications-enabled" => "settings_notifications",
        "source-remove" => "source_remove",
        "hosters-update" => "hosters_update",
        "hosters-add" => "hoster_add",
        "hosters-docs" | "add-hoster-docs" => "hosters_docs",
        "add-hoster-url" | "add-hoster-check" => "hoster_add_check",
        "add-hoster-submit" => "hoster_add_confirm",
        "add-hoster-cancel" => "hoster_add_cancel",
        "hoster-update-keep" => "hoster_update_keep",
        "hoster-update-allow" => "hoster_update_allow",
        "sources-remove-all" | "downloads-sources-delete-all-button" => "source_remove_all",
        "sources-sync" | "downloads-sources-sync-button" => "sources_sync",
        "source-count" => "source_options",
        "add-source-submit" => "source_add_confirm",
        "add-source-cancel" => "source_add_cancel",
        "themes-web-store" => "theme_store",
        "theme-set" | "theme-unset" => "theme_set",
        "themes-clear" | "theme-delete" => "theme_delete",
        "theme-author" => "theme_author",
        "settings-replace-confirm" => "settings_replace_folder",

        // ---- integrations ----
        "integration-steam-connect"
        | "integration-epic-connect"
        | "integration-retroachievements-connect"
        | "integration-steam-sign-in"
        | "integration-epic-sign-in"
        | "integration-retroachievements-sign-in"
        | "sidebar-ra-connect"
        | "achievements-ra-connect"
        | "ra-connect" => "integration_connect",
        "integration-steam-disconnect"
        | "integration-epic-disconnect"
        | "integration-retroachievements-disconnect" => "integration_disconnect",
        "integration-steam-sync"
        | "integration-epic-sync"
        | "integration-retroachievements-sync"
        | "integration-steam-check"
        | "integration-epic-check" => "integration_sync",
        "integration-steam-cancel" | "integration-epic-cancel" | "ra-cancel" => {
            "integration_cancel"
        }
        "ra-create-account" => "integration_create_account",
        "ra-password-reveal" | "ra-web-api-key-reveal" => "password_show",
        "integrations-real-debrid-save"
        | "integrations-torbox-save"
        | "integrations-premiumize-save"
        | "integrations-all-debrid-save" => "debrid_save",

        // ---- emulators ----
        "emulation-back" | "emulation-detail-back-button" => "emulator_back",
        "remove-emulator" | "emulation-detail-remove-emulator" => "emulator_remove",
        "add-rom-folder"
        | "setup-rom-add"
        | "setup-rom-browse"
        | "setup-rom-remove"
        | "setup-rom-change"
        | "emulation-detail-add-folder" => "emulator_rom_folder",
        "library-rescan" | "detail-rescan" | "emulation-detail-rescan" => "emulator_rescan",
        "save-location-select"
        | "save-location-browse"
        | "game-emu-wii-browse"
        | "emulation-detail-save-location-browse" => "emulator_save_location",
        "roms-prev" | "roms-next" => "emulator_roms_page",
        "setup-continue" | "setup-download-ready" => "emulator_setup_continue",
        "setup-back" | "setup-download-back" => "emulator_setup_back",
        "setup-skip" | "setup-cancel-scan" => "emulator_setup_skip",
        "retroarch-start-setup" => "emulator_setup",
        "setup-browse" | "setup-no-emulator" | "setup-website" => "emulator_setup_find",
        "setup-firmware-check"
        | "setup-firmware-folder"
        | "setup-firmware-guide"
        | "setup-bios-check"
        | "setup-bios-folder" => "emulator_setup_firmware",
        "setup-done-browse" | "setup-done-manage" => "emulator_setup_done",
        "setup-cores-install"
        | "setup-cores-change"
        | "setup-cores-reset"
        | "emulation-detail-install-all-cores"
        | "emulation-detail-cores-folder-change"
        | "emulation-detail-cores-folder-reset" => "emulator_cores",
        "emulation-detail-executable-button" | "emulation-detail-redetect-button" => {
            "emulator_executable"
        }
        "onboarding-next" | "onboarding-dot" | "onboarding-dont-show" => "classics_onboarding",

        // ---- recompilations ----
        "recomp-install" | "recomp-continue" => "recompilation_install",
        "recomp-update" => "recompilation_update",
        "recomp-update-pkg"
        | "recomp-rom"
        | "recomp-change-file"
        | "recomp-rom-download"
        | "recomp-rom-file"
        | "rom-source"
        | "rom-source-filter" => "recompilation_rom",
        "recomp-change-location" | "rom-download-change" | "rom-download-path" => {
            "recompilation_folder"
        }
        "recomp-more" => "recompilation_menu",
        "recomp-github" => "recompilation_github",
        "release-rail-item" => "recompilation_option",

        // ---- modals ----
        "modal-close" | "modal-back" | "modal-header-back" | "file-explorer-close" => "modal_close",
        "confirm-ok"
        | "prompt-ok"
        | "cloud-confirm-ok"
        | "confirmation-modal-confirm-button"
        | "power-question-confirm" => "modal_confirm",
        "confirm-cancel"
        | "prompt-cancel"
        | "cloud-confirm-cancel"
        | "playtime-cancel"
        | "confirmation-modal-cancel-button"
        | "power-question-cancel" => "modal_cancel",
        "confirm-check" | "confirm-link" => "modal_option",
        "crop-apply" => "image_crop_apply",
        "crop-cancel" => "image_crop_cancel",
        "crop-grid" | "crop-zoom-in" | "crop-zoom-out" | "crop-rotate" | "crop-reset"
        | "crop-slider" => "image_crop_tool",
        "toast-close" | "big-picture-toast-close" | "chat-report-toast-close" => "toast_close",
        "big-picture-toast-action" => "toast_action",
        "content-report-submit" | "screenshot-report-submit" => "content_report",
        "error-fallback-restart" | "error-fallback-copy" => "error_screen",
        "launcher-open-hydra" => "launcher_open_hydra",
        "launcher-close" => "launcher_close",
        // help links whose id ends in "-guide" (the Downloads page's
        // "Downloading metadata (?)", the Wii saves pages)
        "downloading-metadata-guide" | "local-saves-wii-guide" | "game-emu-wii-guide" => {
            "help_center"
        }

        // ---- Big Picture ----
        "game-description-body" | "game-description-bottom-entry" => "game_description",
        "library-filters-collections-button" | "library-filters-console-select" => {
            "library_filters"
        }
        "library-collection-name"
        | "library-collection-name-field"
        | "library-collection-name-save"
        | "library-collection-delete" => "collection_edit",
        "library-collection-name-cancel"
        | "library-collection-delete-cancel"
        | "blocked-launch-confirm-cancel"
        | "big-picture-retroarch-battery-keep-cancel"
        | "downloads-question-keep"
        | "notifications-dialog-cancel" => "modal_cancel",
        "library-collection-delete-confirm"
        | "blocked-launch-confirm-ok"
        | "downloads-question-accept"
        | "notifications-dialog-confirm"
        | "prompt-accept" => "modal_confirm",
        "downloads-question-archive" | "confirmation-modal-source-archive" => "modal_option",
        "prompt-close"
        | "blocked-launch-conflict-close"
        | "blocked-launch-epic-close"
        | "big-picture-retroarch-battery-close" => "modal_close",
        "big-picture-retroarch-battery-keep-confirm" => "cloud_save_setup",
        "blocked-launch-conflict-cloud" => "cloud_save_keep_cloud",
        "blocked-launch-conflict-local" => "cloud_save_keep_local",
        "blocked-launch-conflict-launch" => "game_play_anyway",
        "blocked-launch-conflict-retry"
        | "download-game-files-retry"
        | "sidebar-notifications-retry"
        | "sidebar-notifications-retry-older" => "retry",
        "blocked-launch-epic-folder" => "epic_cloud_folder",
        "blocked-launch-epic-local"
        | "blocked-launch-epic-offline"
        | "blocked-launch-epic-play"
        | "blocked-launch-epic-skip" => "epic_play_anyway",
        "blocked-launch-epic-update" | "blocked-epic-update" => "epic_update",
        "blocked-epic-resume" => "epic_resume",
        "blocked-launch-epic-prefix-keep" | "blocked-launch-epic-prefix-older" => {
            "game_compatibility"
        }
        "download-game-modal-files" => "download_files",
        "big-picture:game-screenshots-sort" => "game_screenshots",
        "sidebar-notifications-clear-all" => "notifications_clear",
        "sidebar-notifications-mark-all" => "notifications_mark_read",
        "sidebar-notifications-close" => "notifications_close",
        "notifications-dialog-desktop" | "notifications-dialog-game" => "notification_open",
        "big-picture-guide-button"
        | "big-picture-on-controller-connect-select"
        | "enable-big-picture-sounds"
        | "enable-virtual-keyboard"
        | "enable-diagnostics" => "settings_big_picture",
        "autoplay-game-trailers" | "create-start-menu-shortcut" => "settings_toggle",
        "seed-after-download-complete" => "settings_seeding",
        "extract-files-by-default" => "settings_extract",
        "delete-archive-files-after-extraction-by-default" => "settings_delete_archives",
        "show-download-speed-in-megabytes" => "settings_speed_unit",
        "repack-updates-notifications-enabled" => "settings_notifications",
        "enable-achievement-souvenirs" => "settings_souvenirs",
        "compatibility-prefix-change" | "compatibility-prefix-reset" => "settings_wine_prefix",
        "language-picker-search-input" => "settings_language",
        "real-debrid-enabled"
        | "premiumize-enabled"
        | "all-debrid-enabled"
        | "torbox-enabled"
        | "integrations-real-debrid-input"
        | "integrations-premiumize-input"
        | "integrations-all-debrid-input"
        | "integrations-torbox-input" => "debrid_option",
        "game-customization-preview-overlay" => "game_customize",
        "header-back-button" => "bp_back",
        "big-picture-sidebar-power" => "bp_power",
        "big-picture-power-exit" => "bp_exit",
        "big-picture-power-quit" => "bp_quit",
        "big-picture-power-suspend"
        | "big-picture-power-restart"
        | "big-picture-power-power-off" => "bp_power_action",
        _ => return None,
    })
}

const PREFIXES: &[(&str, &str)] = &[
    // What's New
    ("whats-new-like-", "whats_new_comment_like"),
    ("whats-new-reply-", "whats_new_reply"),
    // sidebar, search
    ("big-picture-sidebar-library-game:", "sidebar_game"),
    ("big-picture-sidebar-library-filter-", "sidebar_filter"),
    ("filter-platform-", "sidebar_filter"),
    ("filter-sort-", "sidebar_filter"),
    ("filter-source-", "sidebar_filter"),
    // the filter menu's "All", "PC", "Classics", "Favorites first" rows
    ("filter-category-", "sidebar_filter"),
    ("filter-favorites-", "sidebar_filter"),
    ("filter-sources-", "sidebar_filter"),
    ("filter-platforms-", "sidebar_filter"),
    ("sidebar-import-", "sidebar_import"),
    // home, catalogue, library
    ("library-card:", "game_card"),
    ("library-classics-onboarding-", "classics_onboarding"),
    ("settings-classics-onboarding-", "classics_onboarding"),
    ("custom-game-match-", "custom_game_match"),
    ("custom-", "library_add_game_edit"),
    ("library-focus-grid-item-", "game_card"),
    ("library-focus-list-item-", "game_card"),
    ("library-filters-tab-", "library_category"),
    ("library-collection-card-", "collection_open"),
    ("scan-choice-", "library_scan_choice"),
    ("library.view_", "library_display"),
    ("sort-", "library_display"),
    ("platform-", "library_filters"),
    ("source-", "library_filters"),
    ("collection-", "library_filters"),
    ("home-weekly-game-", "game_card"),
    ("home-trending-game-", "game_card"),
    ("home-challenge-game-", "game_card"),
    ("catalogue-card:", "game_card"),
    ("catalogue-filter-chip:", "catalogue_filter"),
    ("catalogue-filters-", "catalogue_filter"),
    ("genres-", "catalogue_filter"),
    ("tags-", "catalogue_filter"),
    ("downloadSourceIds-", "catalogue_filter"),
    ("developers-", "catalogue_filter"),
    ("publishers-", "catalogue_filter"),
    ("platforms-", "catalogue_filter"),
    // the groups of tags
    ("tab-", "catalogue_filter_group"),
    // game page
    ("game-similar-", "game_similar"),
    ("game-media-", "game_media"),
    ("media-viewer-", "game_media"),
    ("box-", "game_screenshots"),
    ("game-my-screenshot", "game_screenshots"),
    ("game-screenshots-modal-", "game_screenshots"),
    ("section-header-", "game_section"),
    ("game-sidebar-", "game_section"),
    ("game-customization-settings-", "game_customize"),
    ("ach:", "game_achievements"),
    ("port:", "recompilation_open"),
    ("lb-row-", "leaderboards_profile"),
    ("lb-", "leaderboards_option"),
    ("side-", "leaderboards_board"),
    ("mine-row-", "leaderboards_board"),
    ("replies-", "review_expand"),
    ("review-show-", "review_expand"),
    ("review-hide-", "review_expand"),
    ("review-original-", "review_expand"),
    ("reply-original-", "review_expand"),
    // downloads
    ("downloads-primary-", "download_pause_resume"),
    ("downloads-options-", "download_menu"),
    ("downloads-main-", "download_open_game"),
    ("download-game-source-", "download_filter"),
    ("download-game-option-", "download_option"),
    ("download-game-modal-disk-", "download_folder"),
    ("user-disk-item-", "download_folder"),
    ("download-game-files-", "download_files"),
    ("epic-install-build-", "epic_install_option"),
    ("epic-extra-", "epic_install_option"),
    ("epic-install-extra-", "epic_install_option"),
    // game options
    ("options-tracking-clear-", "game_options_toggle"),
    ("artwork-tile-", "game_asset"),
    ("asset-tab-", "game_asset"),
    ("game-artwork-tile-", "game_asset"),
    ("proton-", "game_compatibility"),
    ("compat-", "game_compatibility"),
    ("game-compatibility-settings-", "game_compatibility"),
    ("game-launch-settings-", "game_launch_setting"),
    ("game-danger-zone-", "game_danger_zone"),
    ("disc-selection-modal-disc:", "game_discs"),
    ("disc-field-option-", "game_discs"),
    ("disc-region-", "game_discs"),
    ("game-compatibility-", "game_compatibility"),
    // cloud saves
    ("folder-info-", "cloud_save_folder"),
    ("folder-name-", "cloud_save_folder"),
    ("folder-open-", "cloud_save_folder"),
    ("folder-rebind-", "cloud_save_folder"),
    ("folder-remove-", "folder_remove"),
    ("folder-change-", "emulator_rom_folder"),
    ("tree-toggle-", "cloud_save_files"),
    ("big-picture-cloud-save-destination-", "cloud_save_folder"),
    ("cloud-battery-", "cloud_save_setup"),
    ("cloud-legacy-battery-", "cloud_save_setup"),
    ("game-emu-local-", "save_select"),
    ("game-emu-cloud-", "save_select"),
    ("game-emu-upload-", "save_upload"),
    ("game-emu-restore-", "save_restore"),
    ("game-cloud-settings-restore-", "save_restore"),
    ("game-emu-rename-", "save_rename"),
    ("game-emu-delete-", "save_delete"),
    ("cloud-menu-", "save_menu"),
    ("local-save-menu-", "save_menu"),
    ("emulation-cloud-menu-", "save_menu"),
    ("game-cloud-settings-", "save_menu"),
    ("emu-restore-target-", "save_restore"),
    ("emulation-cloud-restore-target-", "save_restore"),
    ("emulation-cloud-rename-", "save_rename"),
    ("memcard-", "memory_card"),
    ("emulation-memcard-", "memory_card"),
    // profile, friends
    ("profile-tab-", "profile_tab"),
    ("profile-card-", "game_card"),
    ("profile-library-game-", "game_card"),
    ("profile-activity-", "game_card"),
    ("profile-friend-", "friend_profile"),
    ("all-friends-", "friend_profile"),
    ("friend-", "chat_open"),
    ("message-", "chat_open"),
    ("chat-row-", "chat_open"),
    ("picker-", "chat_open"),
    ("request-", "friend_profile"),
    ("sent-", "friend_profile"),
    ("accept-", "friend_request_accept"),
    ("refuse-", "friend_request_refuse"),
    ("friends-section-", "friends_section"),
    ("profile-badge-", "profile_badges"),
    ("profile-stat-link-", "cloud_open"),
    ("profile-achievement-", "game_achievements"),
    ("profile-hero-external-", "profile_action"),
    // chat
    ("quick-", "chat_emoji"),
    ("emoji-", "chat_emoji"),
    ("pill-", "chat_emoji"),
    ("react-", "chat_emoji"),
    ("spoiler-", "chat_attach"),
    ("remove-file-", "chat_attach"),
    ("reason-", "chat_report"),
    ("quote-", "chat_quote"),
    ("option-", "support_option"),
    ("choice-", "support_option"),
    ("card-", "support_option"),
    ("article-", "support_article"),
    ("form-", "support_form"),
    ("email-", "support_form"),
    ("rating-", "support_rating"),
    ("img-", "chat_image"),
    // a picture that didn't load
    ("retry-", "chat_image"),
    ("remove-image-", "chat_image"),
    ("reply-", "chat_reply"),
    ("chat-menu-", "chat_menu"),
    // notifications
    ("notification-", "notification_open"),
    ("sidebar-notifications-dropdown-item:", "notification_open"),
    ("sidebar-notifications-dropdown-", "notification_menu"),
    ("dismiss-", "notification_dismiss"),
    // missions, souvenirs, screenshots
    ("mission-claim-", "mission_claim"),
    ("trail-wheel-claim-", "mission_claim"),
    ("trail-detail-claim-", "mission_claim"),
    ("mission-swap-", "mission_swap"),
    ("daily-mission-", "mission_open"),
    ("weekly-mission-", "mission_open"),
    ("trail-", "mission_trail"),
    ("souvenir-like-", "souvenir_like"),
    ("souvenir-lightbox-like:", "souvenir_like"),
    ("souvenir-game-", "souvenir_game"),
    ("souvenir-", "souvenir_open"),
    ("profile-souvenir-", "souvenir_open"),
    ("profile-screenshot-", "screenshot_open"),
    ("local-media-", "screenshot_open"),
    ("viewer-like-", "screenshot_like"),
    ("screenshot-lightbox-like:", "screenshot_like"),
    ("like-", "screenshot_like"),
    ("viewer-frame-", "screenshot_fullscreen"),
    ("viewer-author-", "friend_profile"),
    ("viewer-game-", "game_card"),
    ("viewer-description-", "screenshot_manage"),
    ("viewer-copy-", "screenshot_copy"),
    ("viewer-delete-", "screenshot_delete"),
    ("review-delete-", "screenshot_delete"),
    ("local-delete-", "screenshot_delete"),
    ("local-screenshot-sidebar-delete:", "screenshot_delete"),
    ("local-screenshot-sidebar-upload:", "screenshot_upload"),
    ("screenshot-lightbox-delete:", "screenshot_delete"),
    ("screenshot-lightbox-description:", "screenshot_manage"),
    ("viewer-manage-", "screenshot_manage"),
    ("screenshot-lightbox-manage:", "screenshot_manage"),
    ("screenshot-manage-", "screenshot_manage"),
    ("screenshot-lightbox-status-", "screenshot_close"),
    ("screenshot-lightbox-report:", "content_report"),
    ("screenshot-report-", "content_report"),
    ("review-upload-", "screenshot_upload"),
    ("review-spoiler-", "screenshot_upload_option"),
    ("review-comments-", "screenshot_upload_option"),
    ("review-visibility-", "screenshot_upload_option"),
    ("review-quality-", "screenshot_upload_option"),
    ("viewer-report-", "content_report"),
    ("comment-up-", "comment_vote"),
    ("comment-down-", "comment_vote"),
    ("screenshot-comment-upvote:", "comment_vote"),
    ("screenshot-comment-downvote:", "comment_vote"),
    ("comment-report-", "content_report"),
    ("comment-avatar-", "friend_profile"),
    ("comment-author-", "friend_profile"),
    ("comment-cancel-", "comment_edit"),
    ("comment-save-", "comment_edit"),
    ("comment-edit-", "comment_edit"),
    ("comment-delete-", "comment_delete"),
    ("comments-sort", "comment_sort"),
    ("achievement-", "achievement_open"),
    ("set-", "achievements_set"),
    ("compare-set-", "achievements_set"),
    ("compare-", "achievement_open"),
    ("shop-tab-", "shop_tab"),
    ("shop-item-", "shop_item"),
    // settings, integrations, emulators
    ("settings-cat-", "settings_category"),
    ("tabs-item-settings-page-tabs-", "settings_category"),
    ("account-privacy-", "settings_privacy"),
    ("screenshot-settings-", "settings_screenshots_option"),
    ("screenshots-combo-", "settings_screenshots_hotkey"),
    ("compatibility-", "settings_compatibility"),
    ("download-directories-", "settings_downloads_folder"),
    ("language-picker-item-", "settings_language"),
    ("pr-build", "settings_test_build"),
    ("check-", "settings_toggle"),
    ("hinted-", "settings_toggle"),
    ("settings-", "settings_option"),
    ("downloads-sources-remove-", "source_remove"),
    ("hoster-switch-", "hoster_toggle"),
    ("hoster-setting-", "hoster_setting"),
    ("hoster-save-", "hoster_setting_save"),
    ("hoster-review-", "hoster_update_review"),
    ("hoster-remove-", "hoster_remove"),
    ("integration-", "integration_option"),
    ("debrid-", "debrid_option"),
    ("console-", "emulator_open"),
    ("emulation-overview-", "emulator_open"),
    ("emulation-rom-folder-", "emulator_rom_folder"),
    ("subfolders-", "emulator_rom_folder"),
    ("setup-install-", "emulator_setup_install"),
    ("setup-visit-", "emulator_setup_find"),
    ("setup-", "emulator_setup"),
    ("detail-tab-", "emulator_tab"),
    ("rom-", "emulator_rom"),
    ("res-", "emulator_executable"),
    ("emulation-detail-", "emulator_option"),
    ("recomp-", "recompilation_option"),
    ("guide-", "help_center"),
    ("feedback-kind-", "feedback_step"),
    ("feedback-remove-", "feedback_attach"),
    // Big Picture
    ("backdrop-", "modal_close"),
    ("modal-back-", "modal_close"),
    ("sidebar-modal-back-", "modal_close"),
    ("sidebar-modal-catalogue-filters-", "catalogue_filter_group"),
    ("sidebar-modal-game-settings-", "game_options_category"),
    ("sidebar-modal-home-game-settings-", "game_options_category"),
    (
        "sidebar-modal-library-game-settings-",
        "game_options_category",
    ),
    (
        "sidebar-modal-sidebar-game-settings-",
        "game_options_category",
    ),
    ("tabs-item-", "bp_tab"),
    ("file-explorer-", "bp_file_explorer"),
    ("file-", "chat_file"),
    ("big-picture-diagnostics-", "bp_diagnostics"),
];

/// The main window's screen on a route (Settings is its category:
/// [`settings_screen`]).
pub fn route(route: crate::nav::RouteName) -> &'static str {
    use crate::nav::RouteName;
    match route {
        RouteName::Home => "home",
        RouteName::Catalogue => "catalogue",
        RouteName::Library => "library",
        RouteName::Downloads => "downloads",
        RouteName::Game => "game",
        RouteName::Recompilation => "recompilation",
        RouteName::Settings => "settings.general",
        RouteName::Profile => "profile",
        RouteName::Achievements => "achievements",
        RouteName::Notifications => "notifications",
        RouteName::Shop => "shop",
        RouteName::Leaderboards => "leaderboards",
    }
}

pub fn settings_screen(category: &str) -> &'static str {
    match category {
        "general" => "settings.general",
        "downloads" => "settings.downloads",
        "download_sources" => "settings.download_sources",
        "hosters" => "settings.hosters",
        "notifications" => "settings.notifications",
        "content_gameplay" => "settings.content_gameplay",
        "screenshots" => "settings.screenshots",
        "integrations" => "settings.integrations",
        "compatibility" => "settings.compatibility",
        "account_privacy" => "settings.account_privacy",
        "developer" => "settings.developer",
        "big_picture" => "settings.big_picture",
        "emulation" => "settings.emulation",
        _ => OTHER,
    }
}

/// Big Picture's screens.
pub fn big_picture_route(route: &crate::big_picture::router::Route) -> &'static str {
    use crate::big_picture::router::Route;
    match route {
        Route::Home => "bp.home",
        Route::Catalogue => "bp.catalogue",
        Route::Downloads => "bp.downloads",
        Route::Settings => "bp.settings",
        Route::Library => "bp.library",
        Route::Profile { .. } => "bp.profile",
        Route::Game { .. } => "bp.game",
        Route::GameAchievements { .. } => "bp.achievements",
        Route::ComponentLab | Route::NotFound => OTHER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &'static str, detail: impl Into<Option<&'static str>>) -> Found {
        Found::Button(name, detail.into())
    }

    fn at(list: &'static str, index: usize) -> Found {
        element(&ElementId::from((list, index)))
    }

    #[test]
    fn buttons_that_had_no_name() {
        for (id, name, detail) in [
            ("gallery-next", "game_media", Some("arrows")),
            ("gallery-prev", "game_media", Some("arrows")),
            ("whats-new-pill-comments", "whats_new_comments", None),
            ("whats-new-pill-reaction", "whats_new_reaction", Some("bar")),
            ("whats-new-reaction", "whats_new_reaction", None),
            ("recap-takeover-go", "recap_open", None),
            ("recap-takeover-later", "recap_later", None),
            ("recap-takeover-close", "recap_close", None),
            (
                "repack-instant-gaming",
                "download_option_instant_gaming",
                None,
            ),
        ] {
            assert_eq!(button(id), named(name, detail), "{id}");
        }
        assert_eq!(at("price-offer", 0), named("price_offer", "1"));
    }

    #[test]
    fn a_dialog_that_is_closed_has_a_name() {
        let dialog = |id: &'static str| dialog(&ElementId::Name(id.into()));
        assert_eq!(dialog("whats-new"), Some("whats_new"));
        assert_eq!(dialog("confirm-dialog"), Some("confirm"));
        assert_eq!(dialog("somebody's-dialog"), None);
        assert_eq!(button("modal-close"), named("modal_close", None));
    }

    #[test]
    fn a_filter_says_its_section_and_never_its_value() {
        for (id, section) in [
            ("genres-Action", "genres"),
            ("tags-Open World", "tags"),
            ("downloadSourceIds-0193f1c2-aaaa", "sources"),
            ("developers-Team-Cherry", "developers"),
            (
                "catalogue-filters-modal:catalogue-filter-checkbox:publishers:A:B-C",
                "publishers",
            ),
        ] {
            assert_eq!(button(id), named("catalogue_filter", section), "{id}");
        }
        assert_eq!(
            button("genres-clear"),
            named("catalogue_clear_filters", "genres")
        );
        for (id, section) in [
            ("genres-section", "genres"),
            ("downloadSourceIds-section", "sources"),
            ("release-section", "release_year"),
            ("proton-section", "protondb"),
        ] {
            let section = named("catalogue_filter_section", section);
            assert_eq!(button(id), section, "{id}");
        }
        assert_eq!(catalogue_field("downloadSourceIds"), "filter_sources");
        assert_eq!(catalogue_field("anything"), OTHER);
    }

    #[test]
    fn tabs_and_categories_are_told_apart() {
        assert_eq!(
            button("settings-cat-downloads"),
            named("settings_category", "downloads")
        );
        assert_eq!(
            button("options-danger_zone"),
            named("game_options_category", "danger_zone")
        );
        assert_eq!(
            button("sidebar-modal-library-game-settings-tab-hydra_cloud"),
            named("game_options_category", "hydra_cloud")
        );
        assert_eq!(
            button("profile-tab-missions"),
            named("profile_tab", "missions")
        );
        assert_eq!(at("home-category", 1), named("home_tab", "weekly"));
        assert_eq!(at("lb-scope", 0), named("leaderboards_option", "friends"));
        assert_eq!(
            button("tab-unread"),
            named("notifications_filter", "unread")
        );
    }

    #[test]
    fn a_text_of_the_users_is_no_detail() {
        assert_eq!(
            button("filter-platform-my own console"),
            named("sidebar_filter", None)
        );
        assert_eq!(
            button("library-filters-tab-collection-Secret"),
            named("library_category", None)
        );
        assert_eq!(
            button("section-header-C:\\Games"),
            named("game_section", None)
        );
        assert_eq!(button("something new"), Found::Unknown);
    }

    #[test]
    fn a_place_in_a_list() {
        assert_eq!(at("catalogue-item", 0), named("game_card", "1"));
        assert_eq!(at("home-card", 13), named("game_card", "11_20"));
        // not a list whose places say something
        assert_eq!(at("torrent-row", 3), named("download_files", None));
        assert_eq!(
            button("search-suggestion-2"),
            named("search_suggestion", "3")
        );
        assert_eq!(
            button("catalogue-sort-option-1"),
            named("catalogue_sort", "2")
        );
        for (index, group) in [(9, "10"), (10, "11_20"), (20, "21_50"), (99, "51_100")] {
            assert_eq!(place(index), group);
        }
        assert_eq!(place(usize::MAX), "101_up");
    }

    #[test]
    fn a_screenshots_card_and_a_support_card() {
        assert_eq!(button("card-01HX-comments"), named("screenshot_open", None));
        assert_eq!(button("card-msg1-0-2"), named("support_option", None));
    }

    /// An entry after a shorter one of the same start is never reached.
    #[test]
    fn every_prefix_can_match() {
        for (i, (later, name)) in PREFIXES.iter().enumerate() {
            for (earlier, other) in &PREFIXES[..i] {
                assert!(
                    !later.starts_with(earlier) || name == other,
                    "{earlier} hides {later}"
                );
            }
        }
        for (i, later) in DETAILED.iter().enumerate() {
            for earlier in &DETAILED[..i] {
                assert!(!later.starts_with(earlier), "{earlier} hides {later}");
            }
        }
    }

    /// Otherwise hydra-analytics counts it as `other`.
    #[test]
    fn names_are_shaped_like_names() {
        let is_name = |text: &str| {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        };
        for word in WORDS {
            assert!(is_name(word), "{word}");
        }
        for (_, name) in PREFIXES {
            assert!(is_name(name), "{name}");
        }
    }
}

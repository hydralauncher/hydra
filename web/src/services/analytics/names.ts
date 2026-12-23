import type { SettingsCategoryId } from "@shared";

/**
 * Every screen, button and input name analytics may send. The desktop app uses the same
 * names: a new one goes into both lists. Anything that is
 * not here counts as "other", so ids, titles and typed text can't be sent.
 */
export const OTHER = "other";

const SETTINGS_SCREENS = [
  "settings.general",
  "settings.notifications",
  "settings.content_gameplay",
  "settings.screenshots",
  "settings.integrations",
  "settings.compatibility",
  "settings.account_privacy",
  "settings.big_picture",
  "settings.emulation",
] as const satisfies readonly `settings.${SettingsCategoryId}`[];

export const SCREEN_NAMES = [
  "home",
  "catalogue",
  "library",
  "game",
  ...SETTINGS_SCREENS,
  "profile",
  "achievements",
  "notifications",
  "shop",
  "leaderboards",
  "window.theme_editor",
  "window.retroachievements",
  OTHER,
] as const;

export type ScreenName = (typeof SCREEN_NAMES)[number];

/** The values of `data-track`. */
export const BUTTON_NAMES = [
  // Header, sidebar, bottom bar
  "nav_home",
  "nav_catalogue",
  "nav_library",
  "nav_leaderboards",
  "nav_notifications",
  "nav_profile",
  "nav_settings",
  "sidebar_toggle",
  "sidebar_game",
  "account_menu",
  "friends_toggle",
  "search_history",
  "search_suggestion",
  "sign_in",
  "sign_out",
  "get_desktop",
  "help_center",

  // Game cards, on any screen
  "game_card",
  "game_menu",
  "add_to_library",

  // Home
  "home_hero",
  "home_tab",
  "home_see_all",

  // Catalogue
  "catalogue_mode",
  "catalogue_filters",
  "catalogue_filter",
  "catalogue_clear_filters",
  "catalogue_page",

  // Library
  "library_category",
  "library_display",
  "library_filters",
  "library_new_collection",

  // Game page
  "game_copy_link",
  "game_favorite",
  "game_pin",
  "game_options",
  "game_media",
  "game_achievements",
  "game_screenshots",
  "game_ranking",
  "game_similar",
  "review_submit",
  "review_upvote",
  "review_downvote",
  "review_reply",
  "review_sort",
  "review_load_more",

  // Profile
  "profile_tab",
  "profile_edit",
  "profile_gift",
  "profile_copy_code",
  "profile_badges",
  "profile_friends",
  "profile_store",
  "profile_customize_widgets",
  "profile_more",
  "profile_stats",
  "profile_tab_retry",
  "profile_tab_clear",
  "profile_library_filters",
  "profile_library_filter",
  "profile_library_sort",
  "profile_library_discover",
  "profile_collection_create",
  "profile_collection_menu",
  "profile_collection_rename",
  "profile_collection_copy_link",
  "profile_collection_delete",
  "profile_captures_kind",
  "profile_captures_game",
  "profile_captures_sort",
  "profile_captures_grouping",
  "profile_reviews_stars",
  "profile_reviews_sort",
  "review_read_more",
  "review_translation",
  "review_delete",
  "mission_claim",
  "mission_swap",
  "trail_open",
  "trail_level",
  "trail_claim",
  "souvenir_open",
  "souvenir_like",
  "screenshot_open",
  "screenshot_like",

  // Friends and chat
  "friend_add",
  "friend_request_send",
  "friend_request_accept",
  "friend_request_refuse",
  "friend_request_cancel",
  "friend_remove",
  "friend_block",
  "friend_profile",
  "chat_open",
  "chat_close",
  "chat_send",
  "chat_emoji",
  "chat_image",

  // Notifications
  "notification_open",
  "notifications_filter",
  "notifications_mark_read",
  "notifications_clear",

  // Leaderboards
  "leaderboards_board",
  "leaderboards_option",
  "leaderboards_load_more",

  // Shop
  "shop_tab",
  "shop_item",
  "shop_buy",

  // Settings
  "settings_category",
  "theme_create",
  "theme_store",
  "theme_set",
  "integration_connect",
  "integration_disconnect",
  "integration_sync",

  // Hydra Cloud
  "cloud_open",
  "cloud_checkout",
  "cloud_gift_accept",

  OTHER,
] as const;

export type ButtonName = (typeof BUTTON_NAMES)[number];

/** How a button was pressed. A browser has no `controller`. */
export type InputName = "mouse" | "keyboard" | "controller";

const buttonNames: ReadonlySet<string> = new Set(BUTTON_NAMES);

export const toButtonName = (value: string): ButtonName =>
  buttonNames.has(value) ? (value as ButtonName) : OTHER;

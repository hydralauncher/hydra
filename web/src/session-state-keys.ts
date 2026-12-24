export const SETTINGS_CATEGORY_STORAGE_KEY = "settings-category";
export const SETTINGS_EMULATION_VIEW_STORAGE_KEY = "settings-emulation-view";
export const SETTINGS_EMULATOR_TAB_STORAGE_KEY = "settings-emulator-tab";
export const SETTINGS_RETROARCH_TAB_STORAGE_KEY = "settings-retroarch-tab";

export const LIBRARY_PLATFORMS_STORAGE_KEY = "library-platforms";
export const LIBRARY_SOURCES_STORAGE_KEY = "library-sources";
export const LIBRARY_INSTALLED_ONLY_STORAGE_KEY = "library-installed-only";
export const SIDEBAR_PLATFORMS_STORAGE_KEY = "sidebar-platforms";
export const SIDEBAR_SOURCES_STORAGE_KEY = "sidebar-sources";
export const SIDEBAR_PLAYABLE_ONLY_STORAGE_KEY = "sidebar-playable-only";

export const PROFILE_SCREENSHOT_SORT_STORAGE_KEY = "profile-screenshot-sort-by";
export const PROFILE_SCREENSHOT_GAME_STORAGE_KEY = "profile-screenshot-game";
export const GAME_SCREENSHOT_SORT_STORAGE_KEY = "game-screenshot-sort-by";

export const PROFILE_LIBRARY_SORT_STORAGE_KEY = "profile-library-sort";
export const PROFILE_CAPTURES_SORT_STORAGE_KEY = "profile-captures-sort";
export const PROFILE_CAPTURES_SOUVENIR_SORT_STORAGE_KEY =
  "profile-captures-souvenir-sort";
export const PROFILE_CAPTURES_GROUPING_STORAGE_KEY =
  "profile-captures-grouping";
export const PROFILE_REVIEWS_SORT_STORAGE_KEY = "profile-reviews-sort";

export const SESSION_SCOPED_KEY_PREFIXES = [SETTINGS_EMULATOR_TAB_STORAGE_KEY];

const ALWAYS_SESSION_SCOPED_KEYS = [
  SETTINGS_CATEGORY_STORAGE_KEY,
  SETTINGS_EMULATION_VIEW_STORAGE_KEY,
  SETTINGS_RETROARCH_TAB_STORAGE_KEY,
  "library-view-mode",
  "hydra:big-picture:library-view-mode",
];

const FILTER_SESSION_SCOPED_KEYS = [
  "library-sort-by",
  "library-category",
  "library-collection",
  LIBRARY_PLATFORMS_STORAGE_KEY,
  LIBRARY_SOURCES_STORAGE_KEY,
  LIBRARY_INSTALLED_ONLY_STORAGE_KEY,
  "sidebar-category",
  "sidebar-sort-by",
  "sidebar-favorites-first",
  SIDEBAR_PLATFORMS_STORAGE_KEY,
  SIDEBAR_SOURCES_STORAGE_KEY,
  SIDEBAR_PLAYABLE_ONLY_STORAGE_KEY,
  "profile-sort-by",
  "profile-platform",
  "profile-souvenir-sort-by",
  "profile-souvenir-grouping",
  PROFILE_SCREENSHOT_SORT_STORAGE_KEY,
  PROFILE_LIBRARY_SORT_STORAGE_KEY,
  PROFILE_CAPTURES_SORT_STORAGE_KEY,
  PROFILE_CAPTURES_SOUVENIR_SORT_STORAGE_KEY,
  PROFILE_CAPTURES_GROUPING_STORAGE_KEY,
  PROFILE_REVIEWS_SORT_STORAGE_KEY,
  GAME_SCREENSHOT_SORT_STORAGE_KEY,
  "hydra:big-picture:library-sort-by",
  "hydra:big-picture:library-filter-by",
  "hydra:big-picture:library-tab",
  "hydra:big-picture:sidebar-library-filter",
];

const FILTER_SESSION_SCOPED_KEY_PREFIXES = [
  `${PROFILE_SCREENSHOT_GAME_STORAGE_KEY}:`,
];

export const getSessionScopedKeyPrefixesToClear = (
  persistFiltersAndSorting: boolean
): string[] =>
  persistFiltersAndSorting
    ? [...SESSION_SCOPED_KEY_PREFIXES]
    : [...SESSION_SCOPED_KEY_PREFIXES, ...FILTER_SESSION_SCOPED_KEY_PREFIXES];

export const getSessionScopedKeysToClear = (
  persistFiltersAndSorting: boolean
): string[] =>
  persistFiltersAndSorting
    ? [...ALWAYS_SESSION_SCOPED_KEYS]
    : [...ALWAYS_SESSION_SCOPED_KEYS, ...FILTER_SESSION_SCOPED_KEYS];

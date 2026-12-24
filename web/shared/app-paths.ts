/**
 * Every in-app URL is built here, so pages and links agree on one shape.
 *
 * Paths name the thing on screen (a game, a profile tab, a settings
 * category). Query parameters only carry filters (period, scope, metric).
 * `toAppPath` turns the old hash-router URLs, and the URLs the API still
 * sends in that shape, into the current ones.
 */

export const SETTINGS_CATEGORY_IDS = [
  "general",
  "notifications",
  "content_gameplay",
  "screenshots",
  "integrations",
  "compatibility",
  "account_privacy",
  "big_picture",
  "emulation",
] as const;

export type SettingsCategoryId = (typeof SETTINGS_CATEGORY_IDS)[number];

export const isSettingsCategoryId = (
  value: string | null | undefined
): value is SettingsCategoryId =>
  (SETTINGS_CATEGORY_IDS as readonly string[]).includes(value ?? "");

/** The desktop app linked settings categories by position. */
const LEGACY_SETTINGS_TABS: Record<string, SettingsCategoryId> = {
  "0": "general",
  "1": "content_gameplay",
  "3": "general",
  "4": "integrations",
  "5": "account_privacy",
};

export const settingsCategoryToSlug = (id: SettingsCategoryId) =>
  id.replaceAll("_", "-");

export const settingsCategoryFromSlug = (
  slug: string | null | undefined
): SettingsCategoryId | null => {
  const id = slug?.replaceAll("-", "_");
  return isSettingsCategoryId(id) ? id : null;
};

/** Profile tabs that have their own path. The bare path is Overview with PROFILE_LAYOUT on and Library with it off. */
export const PROFILE_PATH_TABS = [
  "library",
  "reviews",
  "souvenirs",
  "screenshots",
  "missions",
  "edit",
] as const;

export type ProfilePathTab = (typeof PROFILE_PATH_TABS)[number];

export const isProfilePathTab = (
  value: string | null | undefined
): value is ProfilePathTab =>
  (PROFILE_PATH_TABS as readonly string[]).includes(value ?? "");

/** Leaderboard tabs that have their own path. Ranking is the bare path. */
export const LEADERBOARD_PATH_TABS = ["games", "stats"] as const;

export type LeaderboardPathTab = (typeof LEADERBOARD_PATH_TABS)[number];

export const isLeaderboardPathTab = (
  value: string | null | undefined
): value is LeaderboardPathTab =>
  (LEADERBOARD_PATH_TABS as readonly string[]).includes(value ?? "");

export const RETROACHIEVEMENTS_CONNECTION_PATH = "/connect/retroachievements";

/**
 * Router state for a tab switch inside a page: the page keeps its scroll
 * position instead of jumping to the top.
 */
export const KEEP_SCROLL_STATE = { keepScroll: true } as const;

export const shouldKeepScroll = (state: unknown) =>
  typeof state === "object" &&
  state !== null &&
  (state as { keepScroll?: unknown }).keepScroll === true;

const encode = encodeURIComponent;

const decode = (value: string) => {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
};

const withQuery = (path: string, params?: URLSearchParams | null) => {
  const query = params?.toString();
  return query ? `${path}?${query}` : path;
};

const withAnchor = (path: string, anchor?: string | null) =>
  anchor ? `${path}#${anchor}` : path;

const queryOf = (
  values: Record<string, string | null | undefined> | undefined
) => {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(values ?? {})) {
    if (value) params.set(key, value);
  }
  return params;
};

/* Games */

interface GameIdentity {
  shop: string;
  objectId: string;
  title?: string | null;
}

/** Slugs that would collide with a page below a game. */
const RESERVED_GAME_SLUGS = new Set(["achievements"]);
const MAX_GAME_SLUG_LENGTH = 80;

/**
 * Builds the readable part of a game URL. It is cosmetic: the page finds the
 * game by shop and objectId, and fixes a wrong slug once the title loads.
 * Titles without Latin letters or digits get no slug.
 */
export const slugifyGameTitle = (title: string | null | undefined) => {
  const slug = (title ?? "")
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/['’]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, MAX_GAME_SLUG_LENGTH)
    .replace(/-+$/, "");

  return RESERVED_GAME_SLUGS.has(slug) ? "" : slug;
};

const gameTitleHints = new Map<string, string>();
const MAX_GAME_TITLE_HINTS = 500;
const gameHintKey = (shop: string, objectId: string) => `${shop}:${objectId}`;

const rememberGameTitle = ({ shop, objectId, title }: GameIdentity) => {
  if (!title) return;
  const key = gameHintKey(shop, objectId);
  gameTitleHints.delete(key);
  gameTitleHints.set(key, title);
  if (gameTitleHints.size > MAX_GAME_TITLE_HINTS) {
    const oldest = gameTitleHints.keys().next().value;
    if (oldest !== undefined) gameTitleHints.delete(oldest);
  }
};

/**
 * The title from the last in-app link to this game. The URL no longer
 * carries the title, so the page header uses this until the game loads.
 */
export const getGameTitleHint = (shop: string, objectId: string) =>
  gameTitleHints.get(gameHintKey(shop, objectId)) ?? "";

export const buildGameBasePath = ({
  shop,
  objectId,
}: Pick<GameIdentity, "shop" | "objectId">) =>
  `/game/${shop}/${encode(objectId)}`;

const gameRootPath = (game: GameIdentity) => {
  rememberGameTitle(game);
  const slug = slugifyGameTitle(game.title);
  const base = buildGameBasePath(game);
  return slug ? `${base}/${slug}` : base;
};

export const buildGamePath = (
  game: GameIdentity,
  { reviews = false }: { reviews?: boolean } = {}
) => withAnchor(gameRootPath(game), reviews ? "reviews" : null);

export const buildGameAchievementsPath = (
  game: GameIdentity,
  userId?: string | null
) => withQuery(`${gameRootPath(game)}/achievements`, queryOf({ user: userId }));

/** True on the game's page and on the pages below it. */
export const isGamePath = (
  pathname: string,
  game: Pick<GameIdentity, "shop" | "objectId">
) => {
  const base = buildGameBasePath(game);
  return pathname === base || pathname.startsWith(`${base}/`);
};

/* Profiles */

export const buildProfilePath = (
  userId: string,
  tab?: ProfilePathTab | null,
  itemId?: string | null
) => {
  const base = `/profile/${encode(userId)}`;
  if (!tab) return base;
  return itemId ? `${base}/${tab}/${encode(itemId)}` : `${base}/${tab}`;
};

export const PROFILE_COLLECTION_PARAM = "collection";

export const buildProfileCollectionPath = (
  userId: string,
  collectionId: string
) =>
  withQuery(
    buildProfilePath(userId, "library"),
    queryOf({ [PROFILE_COLLECTION_PARAM]: collectionId })
  );

/** The user id in a `/profile/:userId/...` path, or null. */
export const getProfilePathUserId = (path: string) => {
  const match = /^\/profile\/([^/?#]+)/.exec(path);
  return match ? decode(match[1]) : null;
};

/* Library */

export const buildLibraryPath = (collectionId?: string | null) =>
  collectionId ? `/library/collections/${encode(collectionId)}` : "/library";

/* Settings */

export const buildSettingsPath = (
  category?: SettingsCategoryId | null,
  {
    params,
    anchor,
  }: {
    params?: Record<string, string | null | undefined>;
    anchor?: string;
  } = {}
) =>
  withAnchor(
    withQuery(
      category ? `/settings/${settingsCategoryToSlug(category)}` : "/settings",
      queryOf(params)
    ),
    anchor
  );

/* Leaderboards */

export const buildLeaderboardsPath = ({
  tab,
  game,
  metric,
  scope,
  source,
}: {
  tab?: string | null;
  game?: { shop: string; objectId: string } | null;
  metric?: string | null;
  scope?: string | null;
  source?: string | null;
} = {}) => {
  let path = "/leaderboards";
  if (game) path += `/games/${game.shop}/${encode(game.objectId)}`;
  else if (isLeaderboardPathTab(tab)) path += `/${tab}`;

  return withQuery(path, queryOf({ metric, scope, source }));
};

/* Standalone tabs */

export const buildThemeEditorPath = (themeId: string) =>
  `/theme-editor/${encode(themeId)}`;

/* Old URLs */

const APP_ORIGIN = "http://hydra.invalid";

const takeParam = (params: URLSearchParams, name: string) => {
  const value = params.get(name);
  params.delete(name);
  return value;
};

const segmentsOf = (pathname: string) =>
  pathname.split("/").filter(Boolean).map(decode);

const toLegacySettingsCategory = (
  tab: string | null
): SettingsCategoryId | null => {
  if (!tab) return null;
  if (isSettingsCategoryId(tab)) return tab;
  return LEGACY_SETTINGS_TABS[tab] ?? settingsCategoryFromSlug(tab);
};

/** Returns the current path for an old one, or null when it is current. */
const mapLegacyPath = (
  pathname: string,
  params: URLSearchParams
): string | null => {
  const segments = segmentsOf(pathname);
  const [root] = segments;

  if (root === "profile") {
    if (
      segments[1] === "integrations" &&
      (segments[2] === "retroachievements" || segments[2] === "steam")
    ) {
      return buildSettingsPath("integrations");
    }

    const userId =
      segments.length === 1
        ? takeParam(params, "userId")
        : segments.length === 2
          ? segments[1]
          : null;
    if (!userId) return null;

    const hadLegacyParams =
      segments.length === 1 ||
      ["tab", "souvenir", "screenshot", "edit"].some((name) =>
        params.has(name)
      );
    if (!hadLegacyParams) return null;

    const tab = takeParam(params, "tab");
    const souvenir = takeParam(params, "souvenir");
    const screenshot = takeParam(params, "screenshot");
    const edit = takeParam(params, "edit");

    if (souvenir) return buildProfilePath(userId, "souvenirs", souvenir);
    if (screenshot) return buildProfilePath(userId, "screenshots", screenshot);
    if (edit === "profile") return buildProfilePath(userId, "edit");
    return buildProfilePath(userId, isProfilePathTab(tab) ? tab : null);
  }

  if (root === "badges" && segments.length <= 2) {
    // There is no badge page. The badges show on the profile.
    params.delete("name");
    return buildProfilePath("me");
  }

  if (root === "game" && segments.length === 3) {
    const title = takeParam(params, "title");
    const reviews = takeParam(params, "reviews") === "true";
    const reviewId = takeParam(params, "reviewId");
    if (!title && !reviews && !reviewId) return null;

    return buildGamePath(
      { shop: segments[1], objectId: segments[2], title },
      { reviews: reviews || Boolean(reviewId) }
    );
  }

  if (root === "achievements" && segments.length === 1) {
    const shop = takeParam(params, "shop");
    const objectId = takeParam(params, "objectId");
    const title = takeParam(params, "title");
    const userId = takeParam(params, "userId");
    if (!shop || !objectId) return "/";

    return buildGameAchievementsPath({ shop, objectId, title }, userId);
  }

  if (root === "settings" && segments.length === 1) {
    let category = toLegacySettingsCategory(takeParam(params, "tab"));
    if (!category && params.has("theme")) category = "general";
    return category ? buildSettingsPath(category) : null;
  }

  if (root === "library" && segments.length === 1) {
    const collectionId = takeParam(params, "collection");
    return collectionId ? buildLibraryPath(collectionId) : null;
  }

  if (root === "leaderboards" && segments.length === 1) {
    if (!params.has("tab") && !params.has("shop")) return null;

    const tab = takeParam(params, "tab");
    const shop = takeParam(params, "shop");
    const objectId = takeParam(params, "objectId");
    return buildLeaderboardsPath({
      tab,
      game: tab === "games" && shop && objectId ? { shop, objectId } : null,
    });
  }

  if (root === "theme-editor" && segments.length === 1) {
    const themeId = takeParam(params, "themeId");
    return themeId ? buildThemeEditorPath(themeId) : null;
  }

  if (root === "retroachievements-connection") {
    return RETROACHIEVEMENTS_CONNECTION_PATH;
  }

  return null;
};

/**
 * Turns a hash-router URL (`/#/game/...`) or an old path shape into the
 * current path. Current paths and links to other sites come back as given.
 */
export const toAppPath = (url: string): string => {
  const appOrigin = globalThis.location?.origin;

  let parsed: URL;
  try {
    parsed = new URL(url.startsWith("#/") ? url.slice(1) : url, APP_ORIGIN);
  } catch {
    return url;
  }

  if (parsed.origin !== APP_ORIGIN && parsed.origin !== appOrigin) return url;

  if (parsed.pathname === "/" && parsed.hash.startsWith("#/")) {
    parsed = new URL(parsed.hash.slice(1), APP_ORIGIN);
  }

  const params = new URLSearchParams(parsed.search);
  const mapped = mapLegacyPath(parsed.pathname, params);

  if (!mapped) return `${parsed.pathname}${parsed.search}${parsed.hash}`;

  // The mapped path may carry its own query and anchor; the old URL's
  // leftover query parameters and anchor are added to them.
  const target = new URL(mapped, APP_ORIGIN);
  params.forEach((value, key) => target.searchParams.append(key, value));
  const hash = target.hash || parsed.hash;
  return `${target.pathname}${target.search}${hash}`;
};

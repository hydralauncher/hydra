import {
  readStoredSouvenirGrouping,
  readStoredSouvenirSort,
} from "@renderer/helpers";
import {
  readStoredScreenshotSort,
  storeScreenshotPreference,
} from "@renderer/components/screenshots";
import {
  PROFILE_CAPTURES_GROUPING_STORAGE_KEY,
  PROFILE_CAPTURES_SORT_STORAGE_KEY,
  PROFILE_CAPTURES_SOUVENIR_SORT_STORAGE_KEY,
  PROFILE_SCREENSHOT_GAME_STORAGE_KEY,
  PROFILE_SCREENSHOT_SORT_STORAGE_KEY,
} from "@renderer/session-state-keys";
import type {
  ProfileScreenshot,
  ProfileSouvenir,
  ScreenshotGameFilterItem,
  ScreenshotShop,
  SouvenirSort,
} from "@types";

export type CaptureKind = "all" | "souvenirs";
export type CaptureSource = "shots" | "souvenirs";
export type CaptureSort = "newest" | "rarest" | "liked";
export type CaptureOrder = "time" | "souvenirs-first" | "shots-first";

export type Capture =
  | { source: "shots"; key: string; time: number; item: ProfileScreenshot }
  | { source: "souvenirs"; key: string; time: number; item: ProfileSouvenir };

export interface CaptureList {
  items: Capture[];
  end: number | null;
  hasMore: boolean;
}

export interface CaptureGame {
  value: string;
  shop: ScreenshotShop;
  title: string | null;
  iconUrl: string | null;
  count: number;
}

export const ALL_GAMES = "all";
export const CUSTOM_GAMES = "custom";

export const EMPTY_CAPTURE_LIST: CaptureList = {
  items: [],
  end: null,
  hasMore: false,
};

const getGameValue = (shop: ScreenshotShop, objectId: string | null) =>
  shop === "custom" ? CUSTOM_GAMES : `${shop}:${objectId}`;

export const getSouvenirGameValue = (souvenir: ProfileSouvenir) =>
  getGameValue(souvenir.shop, souvenir.objectId);

export const getScreenshotGameValue = (screenshot: ProfileScreenshot) =>
  screenshot.isCustomGame
    ? CUSTOM_GAMES
    : getGameValue(screenshot.shop, screenshot.objectId);

export const getListedGameValue = (game: ScreenshotGameFilterItem) =>
  getGameValue(game.shop, game.objectId);

export const parseGameValue = (value: string) => {
  if (value === ALL_GAMES) return { shop: null, objectId: null };
  const separator = value.indexOf(":");
  if (separator < 0) {
    return { shop: value as ScreenshotShop, objectId: null };
  }
  return {
    shop: value.slice(0, separator) as ScreenshotShop,
    objectId: value.slice(separator + 1),
  };
};

const lastTime = (items: { capturedAt: number }[]) =>
  items.at(-1)?.capturedAt ?? null;

export const toScreenshotList = (
  items: ProfileScreenshot[],
  hasMore: boolean
): CaptureList => ({
  items: items.map((item) => ({
    source: "shots",
    key: `shots:${item.id}`,
    time: item.capturedAt,
    item,
  })),
  end: lastTime(items),
  hasMore,
});

export const toSouvenirList = (
  items: ProfileSouvenir[],
  hasMore: boolean,
  game: string
): CaptureList => ({
  items: items
    .filter((item) => game === ALL_GAMES || getSouvenirGameValue(item) === game)
    .map((item) => ({
      source: "souvenirs",
      key: `souvenirs:${item.id}`,
      time: item.capturedAt,
      item,
    })),
  end: lastTime(items),
  hasMore,
});

const chain = (
  first: CaptureList,
  firstSource: CaptureSource,
  second: CaptureList,
  secondSource: CaptureSource
) => {
  if (first.hasMore) return { items: first.items, next: firstSource };
  return {
    items: [...first.items, ...second.items],
    next: second.hasMore ? secondSource : null,
  };
};

const getNextByTime = (
  shots: CaptureList,
  souvenirs: CaptureList
): CaptureSource | null => {
  if (shots.hasMore && souvenirs.hasMore) {
    return (shots.end ?? Infinity) >= (souvenirs.end ?? Infinity)
      ? "shots"
      : "souvenirs";
  }
  if (shots.hasMore) return "shots";
  return souvenirs.hasMore ? "souvenirs" : null;
};

const mergeByTime = (shots: CaptureList, souvenirs: CaptureList) => {
  const items: Capture[] = [];
  const shotsEnd = shots.hasMore ? (shots.end ?? Infinity) : -Infinity;
  const souvenirsEnd = souvenirs.hasMore
    ? (souvenirs.end ?? Infinity)
    : -Infinity;
  let shotIndex = 0;
  let souvenirIndex = 0;

  while (
    shotIndex < shots.items.length ||
    souvenirIndex < souvenirs.items.length
  ) {
    const shot = shots.items[shotIndex];
    const souvenir = souvenirs.items[souvenirIndex];

    if (shot && (!souvenir || shot.time >= souvenir.time)) {
      if (shot.time < souvenirsEnd) break;
      items.push(shot);
      shotIndex += 1;
    } else {
      if (souvenir.time <= shotsEnd) break;
      items.push(souvenir);
      souvenirIndex += 1;
    }
  }

  return { items, next: getNextByTime(shots, souvenirs) };
};

export const mergeCaptures = (
  shots: CaptureList,
  souvenirs: CaptureList,
  order: CaptureOrder
): { items: Capture[]; next: CaptureSource | null } => {
  if (order === "souvenirs-first") {
    return chain(souvenirs, "souvenirs", shots, "shots");
  }
  if (order === "shots-first") {
    return chain(shots, "shots", souvenirs, "souvenirs");
  }
  return mergeByTime(shots, souvenirs);
};

export const groupSouvenirsByGame = (souvenirs: ProfileSouvenir[]) => {
  const groups = new Map<string, ProfileSouvenir[]>();
  for (const souvenir of souvenirs) {
    const group = groups.get(souvenir.gameId);
    if (group) group.push(souvenir);
    else groups.set(souvenir.gameId, [souvenir]);
  }
  return [...groups.values()];
};

export const countCaptureGames = (
  screenshotGames: ScreenshotGameFilterItem[],
  souvenirs: ProfileSouvenir[]
): CaptureGame[] => {
  const games = new Map<string, CaptureGame>();

  for (const game of screenshotGames) {
    if (game.count <= 0) continue;
    const value = getListedGameValue(game);
    const known = games.get(value);
    if (known) known.count += game.count;
    else {
      games.set(value, {
        value,
        shop: game.shop,
        title: game.title,
        iconUrl: game.iconUrl,
        count: game.count,
      });
    }
  }

  for (const souvenir of souvenirs) {
    const value = getSouvenirGameValue(souvenir);
    const known = games.get(value);
    if (known) {
      known.count += 1;
      known.title ??= souvenir.gameTitle;
      known.iconUrl ??= souvenir.gameIconUrl;
    } else {
      games.set(value, {
        value,
        shop: souvenir.shop,
        title: souvenir.gameTitle,
        iconUrl: souvenir.gameIconUrl,
        count: 1,
      });
    }
  }

  return [...games.values()].sort(
    (a, b) =>
      Number(a.value === CUSTOM_GAMES) - Number(b.value === CUSTOM_GAMES) ||
      b.count - a.count
  );
};

const readPreference = (key: string) => {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
};

export const readCaptureSort = (): CaptureSort => {
  const saved = readPreference(PROFILE_CAPTURES_SORT_STORAGE_KEY);
  if (saved === "newest" || saved === "rarest" || saved === "liked") {
    return saved;
  }
  return readStoredScreenshotSort(PROFILE_SCREENSHOT_SORT_STORAGE_KEY) === "top"
    ? "liked"
    : "newest";
};

export const storeCaptureSort = (sort: CaptureSort) =>
  storeScreenshotPreference(PROFILE_CAPTURES_SORT_STORAGE_KEY, sort);

export const readCaptureSouvenirSort = (): SouvenirSort => {
  const saved = readPreference(PROFILE_CAPTURES_SOUVENIR_SORT_STORAGE_KEY);
  return saved === "recent" || saved === "oldest" || saved === "rare"
    ? saved
    : readStoredSouvenirSort();
};

export const storeCaptureSouvenirSort = (sort: SouvenirSort) =>
  storeScreenshotPreference(PROFILE_CAPTURES_SOUVENIR_SORT_STORAGE_KEY, sort);

export const readCaptureGrouping = () => {
  const saved = readPreference(PROFILE_CAPTURES_GROUPING_STORAGE_KEY);
  return saved === "game" || saved === "none"
    ? saved === "game"
    : readStoredSouvenirGrouping() === "game";
};

export const storeCaptureGrouping = (isGrouped: boolean) =>
  storeScreenshotPreference(
    PROFILE_CAPTURES_GROUPING_STORAGE_KEY,
    isGrouped ? "game" : "none"
  );

const getGameKey = (userId: string) =>
  `${PROFILE_SCREENSHOT_GAME_STORAGE_KEY}:${userId}`;

export const readCaptureGame = (userId: string) =>
  readPreference(getGameKey(userId)) ?? ALL_GAMES;

export const storeCaptureGame = (userId: string, game: string) =>
  storeScreenshotPreference(getGameKey(userId), game);

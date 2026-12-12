import type {
  DownloadSource,
  Game,
  LocalNotification,
  ShopAssets,
  ShopDetails,
  Theme,
} from "@types";

import { db, getSublevel } from "../../level";

export { db };

export const levelKeys = {
  games: "games",
  game: (shop: string, objectId: string) => `${shop}:${objectId}`,
  user: "user",
  auth: "auth",
  themes: "themes",
  gameShopAssets: "gameShopAssets",
  gameShopCache: "gameShopCache",
  gameShopCacheItem: (shop: string, objectId: string, language: string) =>
    `${shop}:${objectId}:${language}`,
  userPreferences: "userPreferences",
  language: "language",
  downloadSources: "downloadSources",
  localNotifications: "localNotifications",
  chatNotificationCursor: "chatNotificationCursor",
  leaderboardNotificationsShown: "leaderboardNotificationsShown",
};

export const localNotificationsSublevel = getSublevel<LocalNotification>(
  levelKeys.localNotifications
);
export const themesSublevel = getSublevel<Theme>(levelKeys.themes);
export const gamesSublevel = getSublevel<Game>(levelKeys.games);
export const downloadSourcesSublevel = getSublevel<DownloadSource>(
  levelKeys.downloadSources
);
export const gamesShopAssetsSublevel = getSublevel<
  ShopAssets & { updatedAt: number }
>(levelKeys.gameShopAssets);
export const gamesShopCacheSublevel = getSublevel<ShopDetails>(
  levelKeys.gameShopCache
);

import type {
  GameAssetsOptions,
  GameShop,
  GameStats,
  ShopAssets,
} from "@types";

import { HydraApi } from "@main/services";
import { getSublevel } from "../../../level";
import { gamesShopAssetsSublevel, levelKeys } from "@main/level";

export { getGameShopDetails } from "./get-game-shop-details";

const ASSETS_CACHE_MS = 1000 * 60 * 60 * 8;
const STATS_CACHE_MS = 1000 * 60 * 30;

const gamesStatsCacheSublevel = getSublevel("gameStatsAssets");

type Cached<T> = T & { updatedAt: number };

export const getGameAssets = async (
  objectId: string,
  shop: GameShop,
  options?: GameAssetsOptions
): Promise<ShopAssets | null> => {
  if (shop === "custom") return null;

  const key = levelKeys.game(shop, objectId);
  const cached = (await gamesShopAssetsSublevel.get(key)) as
    Cached<ShopAssets> | undefined;

  if (options?.cacheOnly) return cached ?? null;
  if (
    !options?.forceFresh &&
    cached &&
    cached.updatedAt + ASSETS_CACHE_MS > Date.now()
  ) {
    return cached;
  }

  const assets = await HydraApi.get<ShopAssets | null>(
    `/games/${shop}/${objectId}/assets`,
    null,
    { needsAuth: false }
  );
  if (!assets) return cached ?? null;

  const title =
    !options?.forceFresh && cached?.title ? cached.title : assets.title;
  await gamesShopAssetsSublevel.put(key, {
    ...assets,
    title,
    updatedAt: Date.now(),
  });
  return { ...assets, title };
};

export const getGameStats = async (
  objectId: string,
  shop: GameShop
): Promise<GameStats | null> => {
  if (shop === "custom") return null;

  const key = levelKeys.game(shop, objectId);
  const cached = (await gamesStatsCacheSublevel.get(key)) as
    Cached<GameStats> | undefined;
  if (cached && cached.updatedAt + STATS_CACHE_MS > Date.now()) return cached;

  const stats = await HydraApi.get<GameStats>(
    `/games/${shop}/${objectId}/stats`,
    null,
    { needsAuth: false }
  );
  await gamesStatsCacheSublevel.put(key, { ...stats, updatedAt: Date.now() });
  return stats;
};

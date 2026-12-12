import i18next from "i18next";
import type { ComparedAchievements, Game, GameShop } from "@types";
import {
  applyLibraryCollectionOrder,
  buildProfileSouvenirDeletePath,
  getDisplayedPlayTimeInMilliseconds,
  getLibraryCollectionOrderPositions,
} from "@shared";

import { HydraApi } from "@main/services";
import { gamesSublevel, levelKeys } from "@main/level";
import { withComparedAchievementDefinitions } from "@main/services/compared-achievement-definitions";
import { getSublevel } from "./level";

const NAMES_CACHE_MS = 1000 * 60 * 60 * 24;
const namesCache = getSublevel<{ names: string[]; updatedAt: number }>(
  "catalogueNamesCache"
);

export const getCatalogueNames = async (list: "developers" | "publishers") => {
  if (list !== "developers" && list !== "publishers") {
    throw new Error(`Invalid catalogue list: ${list}`);
  }
  const cacheKey = `steam:${list}`;
  const cached = await namesCache.get(cacheKey);
  if (cached && cached.updatedAt + NAMES_CACHE_MS > Date.now()) {
    return cached.names;
  }
  try {
    const names = await HydraApi.get<string[]>(
      `/catalogue/steam/${list}`,
      null,
      { needsAuth: false }
    );
    if (!Array.isArray(names)) throw new Error(`Invalid ${list} response`);
    await namesCache.put(cacheKey, { names, updatedAt: Date.now() });
    return names;
  } catch (error) {
    if (cached) return cached.names;
    throw error;
  }
};

export const getComparedUnlockedAchievements = async (
  objectId: string,
  shop: GameShop,
  userId: string
): Promise<ComparedAchievements> => {
  const language = i18next.language;
  const [achievements, definitions] = await Promise.all([
    HydraApi.get<ComparedAchievements>(
      `/users/${userId}/games/achievements/compare`,
      { shop, objectId, language }
    ),
    HydraApi.get(
      `/games/${shop}/${objectId}/achievements`,
      { language },
      { needsAuth: false }
    ).catch(() => []),
  ]);
  const sorted = achievements.achievements.sort((a, b) => {
    if (a.targetStat.unlocked && !b.targetStat.unlocked) return -1;
    if (!a.targetStat.unlocked && b.targetStat.unlocked) return 1;
    if (a.targetStat.unlocked && b.targetStat.unlocked) {
      return b.targetStat.unlockTime! - a.targetStat.unlockTime!;
    }
    return Number(a.hidden) - Number(b.hidden);
  });
  return withComparedAchievementDefinitions(
    { ...achievements, achievements: sorted },
    Array.isArray(definitions) ? definitions : []
  );
};

export const setCollectionGameOrder = async (
  collectionId: string,
  games: { shop: GameShop; objectId: string }[]
) => {
  await HydraApi.put(
    `/profile/games/collections/${encodeURIComponent(collectionId)}/order`,
    {
      games: games
        .filter((game) => game.shop !== "custom")
        .map(({ shop, objectId }) => ({ shop, objectId })),
    }
  );
  const positions = getLibraryCollectionOrderPositions(games);
  const stored = (await gamesSublevel.iterator().all()) as [string, Game][];
  const updates = stored.flatMap(([key, game]) => {
    const collectionPositions = applyLibraryCollectionOrder(
      game,
      collectionId,
      positions
    );
    return collectionPositions
      ? [{ type: "put" as const, key, value: { ...game, collectionPositions } }]
      : [];
  });
  if (updates.length) await gamesSublevel.batch(updates);
};

export const deleteAchievementSouvenir = async ({
  souvenirId,
}: {
  souvenirId: string;
}) => {
  await HydraApi.delete(buildProfileSouvenirDeletePath(souvenirId));
};

export const getGameReviewPlaytime = async (
  shop: GameShop,
  objectId: string
) => {
  const game = (await gamesSublevel.get(levelKeys.game(shop, objectId))) as
    Game | undefined;
  return game ? getDisplayedPlayTimeInMilliseconds(game) : 0;
};

/** The desktop app cropped a poster from the art on disk; here the art is used as is. */
export const getCoverPoster = async (url: string) => url;

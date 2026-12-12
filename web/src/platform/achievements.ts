import i18next from "i18next";
import type { GameShop, UserAchievement } from "@types";

import { HydraApi } from "@main/services";
import { getCurrentUser } from "./session";

/**
 * The signed-in user's achievements for a game, as Hydra Cloud has them. The
 * desktop app merges these with what it detects in local files.
 */
export const getUnlockedAchievements = async (
  objectId: string,
  shop: GameShop
): Promise<UserAchievement[]> => {
  const user = getCurrentUser();
  if (!user || shop === "custom") return [];
  return HydraApi.get<UserAchievement[]>(
    `/users/${user.id}/games/achievements`,
    { shop, objectId, language: i18next.language }
  );
};

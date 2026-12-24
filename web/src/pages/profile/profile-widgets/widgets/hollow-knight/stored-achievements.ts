import { bridge, getCurrentUser } from "@renderer/platform";
import type {
  ComparedAchievements,
  SteamAchievement,
  UserAchievement,
} from "@types";
import { loadGameAchievements } from "../game-achievements";

const GAME = { shop: "steam", objectId: "367520" };

const cache = new Map<string, Promise<UserAchievement[]>>();

// The API lists another user's unlocks only to Cloud subscribers. Comparing
// needs just the profile owner to have Cloud. The comparison names no ids, so
// its entries are matched to the definitions by icon and title.
const loadCompared = async (
  userId: string,
  language: string
): Promise<UserAchievement[]> => {
  const params = new URLSearchParams({ ...GAME, language });
  const [compared, definitions] = await Promise.all([
    bridge.hydraApi.get<Partial<ComparedAchievements>>(
      `/users/${userId}/games/achievements/compare?${params.toString()}`,
      { needsAuth: true }
    ),
    bridge.hydraApi.get<SteamAchievement[]>(
      `/games/${GAME.shop}/${GAME.objectId}/achievements?language=${language}`,
      { needsAuth: false }
    ),
  ]);
  return (compared.achievements ?? []).flatMap(
    ({ icon, displayName, targetStat }) => {
      const definition = definitions.find(
        (item) => item.icon === icon && item.displayName === displayName
      );
      if (!definition || !targetStat.unlocked) return [];
      return [
        { ...definition, unlocked: true, unlockTime: targetStat.unlockTime },
      ];
    }
  );
};

export function loadStoredAchievements(userId: string, language: string) {
  if (getCurrentUser()?.id === userId) {
    return loadGameAchievements(userId, GAME, language);
  }
  const key = `${userId}:${language}`;
  let request = cache.get(key);
  if (!request) {
    request = loadCompared(userId, language).catch(() => {
      cache.delete(key);
      return [];
    });
    cache.set(key, request);
  }
  return request;
}

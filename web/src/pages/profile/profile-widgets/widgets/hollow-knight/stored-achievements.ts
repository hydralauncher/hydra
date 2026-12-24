import { bridge } from "@renderer/platform";
import type {
  ComparedAchievements,
  SteamAchievement,
  UserAchievement,
} from "@types";

export type StoredAchievement = Pick<UserAchievement, "name" | "unlockTime">;

const GAME = { shop: "steam", objectId: "367520" };
// Only ids and times are used, so any one language does.
const QUERY = new URLSearchParams({ ...GAME, language: "en" }).toString();

const cache = new Map<
  string,
  { key: string; request: Promise<StoredAchievement[]> }
>();

const loadOwn = async (userId: string): Promise<StoredAchievement[]> => {
  const unlocked = await bridge.hydraApi.get<UserAchievement[]>(
    `/users/${userId}/games/achievements?${QUERY}`,
    { needsAuth: true }
  );
  return unlocked.filter((achievement) => achievement.unlocked !== false);
};

// The API lists another user's unlocks only to Cloud subscribers. Comparing
// needs just the profile owner to have Cloud. The comparison names no ids, so
// its entries are matched to the definitions by icon and title.
const loadCompared = async (userId: string): Promise<StoredAchievement[]> => {
  const [compared, definitions] = await Promise.all([
    bridge.hydraApi.get<Partial<ComparedAchievements>>(
      `/users/${userId}/games/achievements/compare?${QUERY}`,
      { needsAuth: true }
    ),
    bridge.hydraApi.get<SteamAchievement[]>(
      `/games/${GAME.shop}/${GAME.objectId}/achievements?language=en`,
      { needsAuth: false }
    ),
  ]);
  return (compared.achievements ?? []).flatMap(
    ({ icon, displayName, targetStat }) => {
      const definition = definitions.find(
        (item) => item.icon === icon && item.displayName === displayName
      );
      if (!definition || !targetStat.unlocked) return [];
      return [{ name: definition.name, unlockTime: targetStat.unlockTime }];
    }
  );
};

export function loadStoredAchievements(
  userId: string,
  viewerId: string,
  generation: number
) {
  const key = `${viewerId}:${generation}`;
  const cached = cache.get(userId);
  if (cached?.key === key) return cached.request;
  const request = viewerId === userId ? loadOwn(userId) : loadCompared(userId);
  cache.set(userId, { key, request });
  request.catch(() => {
    if (cache.get(userId)?.request === request) cache.delete(userId);
  });
  return request;
}

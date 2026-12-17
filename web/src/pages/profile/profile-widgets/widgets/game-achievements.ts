import { bridge } from "@renderer/platform";
import type { UserAchievement } from "@types";

const cache = new Map<string, Promise<UserAchievement[]>>();

export function loadGameAchievements(
  userId: string,
  game: { shop: string; objectId: string },
  language: string
) {
  const key = `${userId}:${game.shop}:${game.objectId}:${language}`;
  let request = cache.get(key);
  if (!request) {
    const params = new URLSearchParams({
      shop: game.shop,
      objectId: game.objectId,
      language,
    });
    request = bridge.hydraApi
      .get<UserAchievement[]>(
        `/users/${userId}/games/achievements?${params.toString()}`,
        { needsAuth: true }
      )
      .then((list) => list ?? [])
      .catch(() => {
        cache.delete(key);
        return [];
      });
    cache.set(key, request);
  }
  return request;
}

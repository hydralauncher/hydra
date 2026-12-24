import { bridge } from "@renderer/platform";
import type { SteamAchievement, UserAchievement } from "@types";

const MAX_CONCURRENT_LOADS = 4;

const cache = new Map<string, Promise<UserAchievement[]>>();
const waiting: (() => void)[] = [];
let active = 0;

async function withLoadSlot<T>(task: () => Promise<T>) {
  if (active < MAX_CONCURRENT_LOADS) active++;
  else await new Promise<void>((resolve) => waiting.push(resolve));
  try {
    return await task();
  } finally {
    const next = waiting.shift();
    if (next) next();
    else active--;
  }
}

const withDefinitions = (
  unlocked: UserAchievement[],
  definitions: SteamAchievement[]
) => {
  const byName = new Map(
    definitions.map((definition) => [definition.name, definition])
  );
  return unlocked.map((achievement) => {
    const definition = byName.get(achievement.name);
    if (!definition) return achievement;
    return {
      ...achievement,
      icon: achievement.icon || definition.icon,
      description: achievement.description || definition.description,
      globalUnlockPercentage:
        achievement.globalUnlockPercentage ?? definition.globalUnlockPercentage,
    };
  });
};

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
    request = withLoadSlot(() =>
      Promise.all([
        bridge.hydraApi.get<UserAchievement[]>(
          `/users/${userId}/games/achievements?${params.toString()}`,
          { needsAuth: true }
        ),
        bridge.hydraApi
          .get<SteamAchievement[]>(
            `/games/${game.shop}/${game.objectId}/achievements?language=${language}`,
            { needsAuth: false }
          )
          .catch(() => []),
      ])
    )
      .then(([unlocked, definitions]) =>
        withDefinitions(unlocked ?? [], definitions ?? [])
      )
      .catch(() => {
        cache.delete(key);
        return [];
      });
    cache.set(key, request);
  }
  return request;
}

import { bridge, getCurrentUser } from "@renderer/platform";
import type {
  ComparedAchievements,
  SteamAchievement,
  UserAchievement,
} from "@types";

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

// The comparison names no ids, so its entries are matched by icon and title.
const comparedUnlocks = (
  compared: Partial<ComparedAchievements> | null,
  definitions: SteamAchievement[]
): UserAchievement[] =>
  (compared?.achievements ?? []).flatMap(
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
    // The API lists another user's unlocks only to Cloud subscribers. Comparing
    // needs just the profile owner to have Cloud.
    const isOwn = getCurrentUser()?.id === userId;
    const path = `/users/${userId}/games/achievements${isOwn ? "" : "/compare"}`;
    request = withLoadSlot(() =>
      Promise.all([
        bridge.hydraApi.get(`${path}?${params.toString()}`, {
          needsAuth: true,
        }),
        bridge.hydraApi
          .get<SteamAchievement[]>(
            `/games/${game.shop}/${game.objectId}/achievements?language=${language}`,
            { needsAuth: false }
          )
          .catch((error) => {
            // A comparison can't be matched without them, so it must retry.
            if (!isOwn) throw error;
            return [];
          }),
      ])
    )
      .then(([unlocked, definitions]) =>
        isOwn
          ? withDefinitions(unlocked ?? [], definitions ?? [])
          : comparedUnlocks(unlocked, definitions ?? [])
      )
      .catch(() => {
        cache.delete(key);
        return [];
      });
    cache.set(key, request);
  }
  return request;
}

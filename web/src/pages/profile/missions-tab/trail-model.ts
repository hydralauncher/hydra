import type { Trail, TrailLevel } from "@types";

export type TrailLevelState = "claimed" | "claimable" | "current" | "locked";

export const SEEN_STORAGE_PREFIX = "hydra:gamification:trails-seen:";

type SeenTrails = Record<string, { reached: number; current: number }>;

export const countReached = (trail: Trail) =>
  trail.levels.filter((level) => level.isReached).length;

export const getLevelFraction = (
  trail: Trail,
  level: TrailLevel,
  current = trail.current
) => {
  const previous = trail.levels.find(
    (candidate) => candidate.level === level.level - 1
  );
  const start = previous?.threshold ?? 0;
  return Math.max(
    0,
    Math.min(1, (current - start) / (level.threshold - start))
  );
};

export const getRealState = (
  trail: Trail,
  level: TrailLevel
): TrailLevelState => {
  if (level.isClaimed) return "claimed";
  if (level.isReached) return "claimable";
  const firstLocked = trail.levels.find((candidate) => !candidate.isReached);
  return firstLocked?.level === level.level ? "current" : "locked";
};

export const getDefaultLevel = (trail: Trail) =>
  trail.levels.find((level) => level.isReached && !level.isClaimed)?.level ??
  trail.levels.find((level) => !level.isReached)?.level ??
  trail.levels.length;

export const getDefaultTrail = (trails: Trail[]) => {
  const claimable = trails.find((trail) =>
    trail.levels.some((level) => level.isReached && !level.isClaimed)
  );
  if (claimable) return claimable.key;

  const fraction = (trail: Trail) => {
    const current = trail.levels.find((level) => !level.isReached);
    return current ? getLevelFraction(trail, current) : -1;
  };
  return [...trails].sort((a, b) => fraction(b) - fraction(a))[0]?.key ?? null;
};

export const readSeen = (key: string): SeenTrails | null => {
  try {
    const raw = window.localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as SeenTrails) : null;
  } catch {
    return null;
  }
};

export const writeSeen = (key: string, trails: Trail[]) => {
  try {
    const seen: SeenTrails = {};
    for (const trail of trails) {
      seen[trail.key] = {
        reached: countReached(trail),
        current: trail.current,
      };
    }
    window.localStorage.setItem(key, JSON.stringify(seen));
  } catch {
    // Storage can be unavailable; the animation just won't replay.
  }
};

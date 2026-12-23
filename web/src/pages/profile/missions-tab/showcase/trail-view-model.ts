import type { Trail, TrailKey, TrailLevel } from "@types";
import {
  countReached,
  getLevelFraction,
  getRealState,
  type TrailLevelState,
} from "../trail-model";

export interface Celebration {
  trail: TrailKey;
  level: number;
  fromFraction: number;
  phase: "fill" | "done";
}

export interface TrailLevelView {
  level: TrailLevel;
  state: TrailLevelState;
  fraction: number;
}

export const isClaimable = (level: TrailLevel) =>
  level.isReached && !level.isClaimed;

export const getAmountAt = (
  trail: Trail,
  level: TrailLevel,
  fraction: number
) => {
  const start =
    trail.levels.find((candidate) => candidate.level === level.level - 1)
      ?.threshold ?? 0;
  return Math.round((start + fraction * (level.threshold - start)) * 10) / 10;
};

export const getLevelViews = (
  trail: Trail,
  celebration: Celebration | null
): TrailLevelView[] =>
  trail.levels.map((level) => {
    if (celebration?.phase === "fill" && level.level >= celebration.level) {
      const isFilling = level.level === celebration.level;
      return {
        level,
        state: isFilling ? "current" : "locked",
        fraction: isFilling ? celebration.fromFraction : 0,
      };
    }
    return {
      level,
      state: getRealState(trail, level),
      fraction: getLevelFraction(trail, level),
    };
  });

export const getTrailProgress = (trail: Trail) => {
  const next = trail.levels.find((level) => !level.isReached);
  return {
    levelInProgress: countReached(trail) + 1,
    fraction: next ? getLevelFraction(trail, next) : 1,
  };
};

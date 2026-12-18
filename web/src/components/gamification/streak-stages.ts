import { mixHex } from "./gamification-colors";

// Streak stages (prototype v4.2.0): the flame and the pill fire step up as the streak grows.
export const STREAK_STAGES = [
  { key: "none", minDays: 0 },
  { key: "spark", minDays: 1 },
  { key: "flame", minDays: 7 },
  { key: "bonfire", minDays: 30 },
  { key: "blue_flame", minDays: 100 },
  { key: "legendary_flame", minDays: 365 },
] as const;

export type StreakStage = (typeof STREAK_STAGES)[number];

export function getStreakStageIndex(days: number) {
  return STREAK_STAGES.reduce(
    (found, stage, index) => (days >= stage.minDays ? index : found),
    0
  );
}

// Fire colors per stage: orange up to Bonfire, blue from 100 days, violet from 365.
const FIRE_PALETTES = {
  orange: {
    background: "rgba(255, 90, 60, 0.2)",
    mid: "#ff5a3c",
    hot: "#ffaa36",
    core: "#ffe27a",
  },
  blue: {
    background: "rgba(61, 139, 255, 0.22)",
    mid: "#3d8bff",
    hot: "#7cc4ff",
    core: "#d6f1ff",
  },
  violet: {
    background: "rgba(164, 99, 255, 0.24)",
    mid: "#a463ff",
    hot: "#e08bff",
    core: "#ffd9f6",
  },
} as const;

const FIRE_PALETTE_BY_STAGE: Record<
  StreakStage["key"],
  (typeof FIRE_PALETTES)[keyof typeof FIRE_PALETTES]
> = {
  none: FIRE_PALETTES.orange,
  spark: FIRE_PALETTES.orange,
  flame: FIRE_PALETTES.orange,
  bonfire: FIRE_PALETTES.orange,
  blue_flame: FIRE_PALETTES.blue,
  legendary_flame: FIRE_PALETTES.violet,
};

export function getFirePalette(days: number) {
  return FIRE_PALETTE_BY_STAGE[STREAK_STAGES[getStreakStageIndex(days)].key];
}

export function getAccentFirePalette(accent: string) {
  return {
    background: mixHex(accent, "#161616", 0.74),
    mid: accent,
    hot: mixHex(accent, "#ffffff", 0.35),
    core: mixHex(accent, "#ffffff", 0.7),
  };
}

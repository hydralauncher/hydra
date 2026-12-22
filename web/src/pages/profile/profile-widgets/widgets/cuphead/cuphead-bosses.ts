import type { WidgetSettings } from "../../layout/layout-document";
import {
  CUPHEAD_BASE_BOSSES,
  CUPHEAD_BASE_ISLES,
  CUPHEAD_DLC_ISLE,
  CUPHEAD_ISLES,
  gradeRank,
  levelOf,
} from "./cuphead-tables";
import type { CupheadLevels } from "./cuphead-types";

const ALL_BOSSES = CUPHEAD_ISLES.flatMap((isle) => isle.bosses);

export const readBossSetting = (settings: WidgetSettings): string | null =>
  typeof settings.boss === "string" && ALL_BOSSES.includes(settings.boss)
    ? settings.boss
    : null;

export const hasDlcProgress = (levels: CupheadLevels) =>
  CUPHEAD_DLC_ISLE.bosses.some((key) => {
    const level = levelOf(levels, key);
    return level.played || level.completed;
  });

export const shownIsles = (levels: CupheadLevels) =>
  hasDlcProgress(levels) ? CUPHEAD_ISLES : CUPHEAD_BASE_ISLES;

export const deathBoss = (levels: CupheadLevels, picked: string | null) => {
  const pool = shownIsles(levels).flatMap((isle) => isle.bosses);
  if (picked && pool.includes(picked)) return picked;
  const isOpen = (key: string) => !levelOf(levels, key).completed;
  const open = CUPHEAD_BASE_BOSSES.find(isOpen) ?? pool.find(isOpen);
  if (open) return open;
  const [worst] = [...pool].sort(
    (a, b) =>
      gradeRank(levelOf(levels, a).grade) - gradeRank(levelOf(levels, b).grade)
  );
  return worst ?? CUPHEAD_BASE_BOSSES[0];
};

export const beatenBosses = (levels: CupheadLevels) =>
  ALL_BOSSES.filter((key) => levelOf(levels, key).completed).sort((a, b) => {
    const left = levelOf(levels, a);
    const right = levelOf(levels, b);
    return (
      gradeRank(right.grade) - gradeRank(left.grade) ||
      (left.timeMs ?? Infinity) - (right.timeMs ?? Infinity)
    );
  });

export const resultBoss = (
  levels: CupheadLevels,
  picked: string | null
): string | null => {
  const beaten = beatenBosses(levels);
  if (picked && beaten.includes(picked)) return picked;
  return beaten[0] ?? null;
};

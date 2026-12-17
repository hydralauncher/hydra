import type { WidgetSettings } from "../layout/layout-document";

export const ACH_MAX = 4;
export const ACH_LOOKS = ["list", "shot"] as const;
export type AchLook = (typeof ACH_LOOKS)[number];

export interface AchRef {
  shop: string;
  objectId: string;
  name: string;
}

export interface AchSettings {
  achievements: AchRef[];
  look: AchLook;
}

export const achKey = (ref: AchRef) =>
  `${ref.shop}:${ref.objectId}:${ref.name}`;

const isRef = (value: unknown): value is AchRef => {
  if (!value || typeof value !== "object") return false;
  const { shop, objectId, name } = value as Record<string, unknown>;
  return [shop, objectId, name].every(
    (field) => typeof field === "string" && field.length > 0
  );
};

export function readAchSettings(settings: WidgetSettings): AchSettings {
  const seen = new Set<string>();
  const achievements = (
    Array.isArray(settings.achievements) ? settings.achievements : []
  )
    .filter(isRef)
    .map(({ shop, objectId, name }) => ({ shop, objectId, name }))
    .filter((ref) => {
      const key = achKey(ref);
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .slice(0, ACH_MAX);
  return {
    achievements,
    look: ACH_LOOKS.find((look) => look === settings.look) ?? "list",
  };
}

export function normalizeAchSettings(settings: WidgetSettings): WidgetSettings {
  const { achievements, look } = readAchSettings(settings);
  return { ...(achievements.length > 0 ? { achievements } : {}), look };
}

export const achSlots = (size: { w: number; h: number }) =>
  Math.min(ACH_MAX, size.w * size.h);

export function achTier(percentage: number | null) {
  if (percentage === null) return 0;
  if (percentage <= 5) return 4;
  if (percentage <= 10) return 3;
  if (percentage <= 20) return 2;
  if (percentage <= 50) return 1;
  return 0;
}

export const ACH_TIER_KEYS = [
  "widget_ach_tier_common",
  "widget_ach_tier_uncommon",
  "widget_ach_tier_rare",
  "widget_ach_tier_very_rare",
  "widget_ach_tier_ultra_rare",
] as const;

export const formatAchPercent = (percentage: number) =>
  percentage < 10 ? percentage.toFixed(1) : String(Math.round(percentage));

export function achLayout(size: { w: number; h: number }, count: number) {
  const items = Math.max(1, count);
  const isOne = size.w === 1 && size.h === 1;
  const isGrid = size.w >= 2 && size.h >= 2 && count >= 3;
  const isRow = !isGrid && size.w >= size.h && size.w > 1;
  const footprint = isGrid ? size.h / 2 : isRow ? size.h : size.h / items;
  const isStack = !isOne && footprint >= 2;
  const variant = isGrid ? "grid" : isRow ? "row" : "col";
  const list = isGrid
    ? { gridTemplateColumns: "1fr 1fr", gridTemplateRows: "1fr 1fr" }
    : isRow
      ? { gridTemplateColumns: `repeat(${items}, minmax(0, 1fr))` }
      : { gridTemplateRows: `repeat(${items}, minmax(0, 1fr))` };
  return {
    variant,
    isOne,
    isStack,
    isTile: isOne || (!isGrid && !isRow && !isStack),
    iconSize: isStack ? Math.min(220, 64 + (footprint - 1) * 56) : 0,
    list,
  };
}

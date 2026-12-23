import type { WidgetSettings } from "../layout/layout-document";
import { maxOf, readEnum } from "../layout/layout-rules";

export type AchLook = "list" | "shot";

export const achMax = () => maxOf("ach", "achievements", "maxItems");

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

const isText = (value: unknown, maxLength: number) =>
  typeof value === "string" && value.length > 0 && value.length <= maxLength;

const isRef = (value: unknown): value is AchRef => {
  if (!value || typeof value !== "object") return false;
  const { shop, objectId, name } = value as Record<string, unknown>;
  const maxLength = maxOf("ach", "achievements", "maxLength");
  return (
    isText(shop, maxLength) &&
    isText(objectId, maxLength) &&
    isText(name, maxOf("ach", "achievements", "nameMaxLength"))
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
    .slice(0, achMax());
  return {
    achievements,
    look: readEnum<AchLook>("ach", "look", settings.look),
  };
}

export function normalizeAchSettings(settings: WidgetSettings): WidgetSettings {
  const { achievements, look } = readAchSettings(settings);
  return { ...(achievements.length > 0 ? { achievements } : {}), look };
}

export const achSlots = (size: { w: number; h: number }) =>
  Math.min(achMax(), size.w * size.h);

const ACH_TIER_MAX_PERCENT = [50, 20, 10, 5] as const;

export function achTier(percentage: number | null) {
  if (percentage === null) return 0;
  return ACH_TIER_MAX_PERCENT.filter((max) => percentage <= max).length;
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

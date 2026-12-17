import type { CSSProperties } from "react";
import type { WidgetSettings } from "../layout/layout-document";

export const MAX_SHOTS = 8;
export const SCREENSHOT_ID_LENGTH = 8;

export const SHOT_FX = ["none", "snow", "rays", "crt"] as const;
export type ShotFx = (typeof SHOT_FX)[number];
export type ShotBig = "start" | "end";

export interface ShotCrop {
  x: number;
  y: number;
  z: number;
}

export const DEFAULT_CROP: ShotCrop = { x: 50, y: 50, z: 1 };
export const MIN_ZOOM = 1;
export const MAX_ZOOM = 3;

export interface ShotsSettings {
  ids: string[];
  fx: ShotFx;
  big: ShotBig;
  crops: Record<string, ShotCrop>;
}

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

const readCrop = (value: unknown): ShotCrop | null => {
  if (!value || typeof value !== "object") return null;
  const { x, y, z } = value as Record<string, unknown>;
  if (![x, y, z].every((n) => typeof n === "number" && Number.isFinite(n))) {
    return null;
  }
  return {
    x: clamp(x as number, 0, 100),
    y: clamp(y as number, 0, 100),
    z: clamp(z as number, MIN_ZOOM, MAX_ZOOM),
  };
};

const isDefaultCrop = (crop: ShotCrop) =>
  crop.x === DEFAULT_CROP.x &&
  crop.y === DEFAULT_CROP.y &&
  crop.z === DEFAULT_CROP.z;

export function readShotsSettings(settings: WidgetSettings): ShotsSettings {
  const ids = Array.isArray(settings.screenshotIds)
    ? [
        ...new Set(
          settings.screenshotIds.filter(
            (id): id is string =>
              typeof id === "string" && id.length === SCREENSHOT_ID_LENGTH,
          ),
        ),
      ].slice(0, MAX_SHOTS)
    : [];
  const rawCrops =
    settings.crops && typeof settings.crops === "object"
      ? (settings.crops as Record<string, unknown>)
      : {};
  const crops: Record<string, ShotCrop> = {};
  for (const id of ids) {
    const crop = readCrop(rawCrops[id]);
    if (crop && !isDefaultCrop(crop)) crops[id] = crop;
  }
  return {
    ids,
    fx: SHOT_FX.includes(settings.fx as ShotFx)
      ? (settings.fx as ShotFx)
      : "none",
    big: settings.big === "end" ? "end" : "start",
    crops,
  };
}

export function normalizeShotsSettings(
  settings: WidgetSettings,
): WidgetSettings {
  const { ids, fx, big, crops } = readShotsSettings(settings);
  return {
    ...(ids.length > 0 ? { screenshotIds: ids } : {}),
    ...(fx !== "none" ? { fx } : {}),
    ...(big === "end" ? { big } : {}),
    ...(Object.keys(crops).length > 0 ? { crops } : {}),
  };
}

export const cropOf = (crops: Record<string, ShotCrop>, id: string) =>
  crops[id] ?? DEFAULT_CROP;

export const cropStyle = (crop: ShotCrop): CSSProperties => ({
  objectPosition: `${crop.x}% ${crop.y}%`,
  transform: `scale(${crop.z})`,
  transformOrigin: `${crop.x}% ${crop.y}%`,
});

export const hasBigSide = (count: number) => count >= 3 && count !== 4;

const CELL_WIDTH = 300;
const CELL_HEIGHT = 168;
const CELL_GAP = 16;

export const shotBox = (size: { w: number; h: number }) => ({
  width: size.w * CELL_WIDTH + (size.w - 1) * CELL_GAP,
  height: size.h * CELL_HEIGHT + (size.h - 1) * CELL_GAP,
});

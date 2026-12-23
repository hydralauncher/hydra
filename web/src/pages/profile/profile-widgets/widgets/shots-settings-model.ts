import type { CSSProperties } from "react";
import type { WidgetSettings } from "../layout/layout-document";
import { enumDefault, maxOf, minOf, readEnum } from "../layout/layout-rules";

export const maxShots = () => maxOf("shots", "screenshotIds", "maxItems");
const screenshotIdLength = () => maxOf("shots", "screenshotIds", "length");

export type ShotFx = "none" | "snow" | "rays" | "crt";
export type ShotBig = "start" | "end";

export interface ShotCrop {
  x: number;
  y: number;
  z: number;
}

export const minZoom = () => minOf("shots", "crops", "minZoom");
export const maxZoom = () => maxOf("shots", "crops", "maxZoom");
const maxPercent = () => maxOf("shots", "crops", "maxPercent");

export const defaultCrop = (): ShotCrop => ({
  x: maxPercent() / 2,
  y: maxPercent() / 2,
  z: minZoom(),
});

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
    x: clamp(x as number, 0, maxPercent()),
    y: clamp(y as number, 0, maxPercent()),
    z: clamp(z as number, minZoom(), maxZoom()),
  };
};

const isDefaultCrop = (crop: ShotCrop) => {
  const fallback = defaultCrop();
  return (
    crop.x === fallback.x && crop.y === fallback.y && crop.z === fallback.z
  );
};

export function readShotsSettings(settings: WidgetSettings): ShotsSettings {
  const ids = Array.isArray(settings.screenshotIds)
    ? [
        ...new Set(
          settings.screenshotIds.filter(
            (id): id is string =>
              typeof id === "string" && id.length === screenshotIdLength()
          )
        ),
      ].slice(0, maxShots())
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
    fx: readEnum<ShotFx>("shots", "fx", settings.fx),
    big: readEnum<ShotBig>("shots", "big", settings.big),
    crops,
  };
}

export function normalizeShotsSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { ids, fx, big, crops } = readShotsSettings(settings);
  return {
    ...(ids.length > 0 ? { screenshotIds: ids } : {}),
    ...(fx !== enumDefault("shots", "fx") ? { fx } : {}),
    ...(big !== enumDefault("shots", "big") ? { big } : {}),
    ...(Object.keys(crops).length > 0 ? { crops } : {}),
  };
}

export const cropOf = (crops: Record<string, ShotCrop>, id: string) =>
  crops[id] ?? defaultCrop();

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

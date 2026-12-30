import { isRecord } from "../slot-game/slot-section";

export const count = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0;

export const counts = (value: unknown, length: number): number[] =>
  Array.from({ length }, (_, index) =>
    count(Array.isArray(value) ? value[index] : 0)
  );

export const records = (value: unknown): Record<string, unknown>[] =>
  Array.isArray(value) ? value.filter(isRecord) : [];

export const textOf = (value: unknown): string =>
  typeof value === "string" ? value : "";

export interface IconColors {
  color1: number;
  color2: number;
  glow: boolean;
  glowColor: number;
}

export const readColors = (value: unknown): IconColors => {
  const raw = isRecord(value) ? value : {};
  return {
    color1: count(raw.color1),
    color2: typeof raw.color2 === "number" ? raw.color2 : 3,
    glow: raw.glow === true,
    glowColor: typeof raw.glowColor === "number" ? raw.glowColor : -1,
  };
};

export const ICON_KINDS = [
  "cube",
  "ship",
  "ball",
  "ufo",
  "wave",
  "robot",
  "spider",
  "swing",
  "jetpack",
] as const;

export type IconKind = (typeof ICON_KINDS)[number];

export const PATHS = [
  ["fire", "#ff9a00"],
  ["ice", "#3fd2ff"],
  ["poison", "#5aff1e"],
  ["shadow", "#c84bff"],
  ["lava", "#ff5a00"],
  ["earth", "#d9822b"],
  ["blood", "#ff2a2a"],
  ["metal", "#c8c8c8"],
  ["light", "#ffe600"],
  ["soul", "#ff5aff"],
] as const;

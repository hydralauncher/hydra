import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

export interface SheetData {
  W: number;
  H: number;
  pos: Record<string, [x: number, y: number, w: number, h: number]>;
}

export interface FontData {
  size: number;
  W: number;
  H: number;
  chars: Record<
    string,
    [
      x: number,
      y: number,
      w: number,
      h: number,
      xOffset: number,
      yOffset: number,
      advance: number,
    ]
  >;
  kern: Record<string, number>;
}

export interface GeometryDashNames {
  sheets: Record<
    "atlas" | "paths_sheet" | "rewards_sheet" | "created_sheet",
    SheetData
  >;
  fonts: Record<"big_font" | "gold_font", FontData>;
  mainLevels: {
    id: number;
    name: string;
    difficulty: number;
    stars: number;
  }[];
  colors: [number, number, number][];
  icons: {
    columns: number;
    cell: number;
    kinds: Record<string, { count: number }>;
  };
  createdFrame: {
    list: [x: number, y: number, w: number, h: number];
    height: number;
  };
}

const EMPTY = {
  sheets: {},
  fonts: {},
  mainLevels: [],
  colors: [],
  icons: {},
  createdFrame: {},
} as unknown as GeometryDashNames;

const isNames = (value: unknown): value is GeometryDashNames =>
  isRecord(value) &&
  isRecord(value.sheets) &&
  isRecord(value.fonts) &&
  Array.isArray(value.mainLevels) &&
  Array.isArray(value.colors) &&
  isRecord(value.icons) &&
  isRecord(value.createdFrame);

export const hasNames = (names: GeometryDashNames) =>
  names.mainLevels.length > 0;

export const useGeometryDashNames = createGameText(EMPTY, isNames);

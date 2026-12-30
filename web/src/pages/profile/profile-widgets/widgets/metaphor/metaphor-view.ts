import type { TFunction } from "i18next";
import type { GameArt } from "../slot-game/game-art";
import type { MetaphorText, Pair } from "./metaphor-text";

export interface Box {
  w: number;
  h: number;
}

export interface MetaphorView {
  box: Box;
  variant: string;
  art: GameArt;
  data: MetaphorText;
  t: TFunction<"user_profile">;
  isPt: boolean;
  isEditing: boolean;
  number: (value: number) => string;
}

export const pick = (view: MetaphorView, pair: Pair | undefined): string => {
  if (!pair) return "";
  return view.isPt ? pair[1] : pair[0];
};

export const gameName = (view: MetaphorView, name: string): string =>
  view.isPt ? (view.data.names[name] ?? name) : name;

export const DIFFICULTIES = [
  "storyteller",
  "easy",
  "normal",
  "hard",
  "regicide",
];
export const TIMES_OF_DAY = [
  "daybreak",
  "early_morning",
  "morning",
  "afternoon",
  "evening",
  "night",
  "late_night",
];
export const WEEKDAYS = [
  "flamesday",
  "watersday",
  "arboursday",
  "metalsday",
  "idlesday",
];

export const saveWords = (view: MetaphorView) =>
  view.data.saves[view.isPt ? "pt" : "en"];

export const wordAt = (
  words: readonly string[],
  keys: readonly string[],
  key: string | null
): string => (key ? (words[keys.indexOf(key)] ?? "") : "");

export const two = (value: number) => String(value).padStart(2, "0");

export const playTime = (seconds: number) =>
  `${String(Math.floor(seconds / 3600)).padStart(3, "0")}:${two(Math.floor((seconds % 3600) / 60))}`;

export const monthDay = (view: MetaphorView, month: number, day: number) =>
  view.isPt ? `${day}/${month}` : `${month}/${day}`;

export const share = (value: number, max: number) =>
  `${Math.max(0, Math.min(100, (value / Math.max(1, max)) * 100)).toFixed(1)}%`;

export const dayIndexOf = (days: number[], month: number, day: number) => {
  let total = 0;
  let current = 6;
  while (current !== month) {
    total += days[current - 1] ?? 30;
    current += 1;
    if (current > 12) return -1;
  }
  return total + day - 1;
};

export const WIDE_WIDTH = 600;
export const MID_WIDTH = 440;
export const PAIR_WIDTH = 300;

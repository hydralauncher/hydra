import type { SlotSection } from "../slot-game/slot-section";

export type CupheadWidgetType =
  | "g_cup_slots"
  | "g_cup_equip"
  | "g_cup_list"
  | "g_cup_deaths"
  | "g_cup_coins"
  | "g_cup_results"
  | "g_cup_ach";

export const CUPHEAD_WIDGET_TYPES: readonly CupheadWidgetType[] = [
  "g_cup_slots",
  "g_cup_equip",
  "g_cup_list",
  "g_cup_deaths",
  "g_cup_coins",
  "g_cup_results",
  "g_cup_ach",
];

export const isCupheadType = (type: string): type is CupheadWidgetType =>
  (CUPHEAD_WIDGET_TYPES as readonly string[]).includes(type);

export interface CupheadSlot {
  slot: number;
  hasStats: boolean;
  mugman: boolean;
  basePercent: number;
  dlcPercent: number;
}

export type CupheadSection = SlotSection;

export type CupheadGrade =
  | "d_minus"
  | "d"
  | "d_plus"
  | "c_minus"
  | "c"
  | "c_plus"
  | "b_minus"
  | "b"
  | "b_plus"
  | "a_minus"
  | "a"
  | "a_plus"
  | "s"
  | "p";

export type CupheadDifficulty = "simple" | "regular" | "expert";

export interface CupheadLevel {
  played: boolean;
  completed: boolean;
  grade: CupheadGrade | null;
  difficulty: CupheadDifficulty | null;
  timeMs: number | null;
}

export type CupheadLevels = Readonly<Record<string, CupheadLevel>>;

export interface CupheadSlotCard {
  slot: number;
  empty: boolean;
  mugman: boolean;
  basePercent: number;
  dlcPercent: number;
  map: string | null;
  devil: boolean;
}

export interface CupheadEquip {
  mugman: boolean;
  shotA: string | null;
  shotB: string | null;
  super: string | null;
  charm: string | null;
  weapons: string[];
  supers: string[];
  charms: string[];
}

export interface CupheadList {
  mugman: boolean;
  ingredients: number;
  levels: CupheadLevels;
}

export interface CupheadPlayer {
  deaths: number;
  parries: number;
}

export interface CupheadDeaths {
  mugman: boolean;
  players: CupheadPlayer[];
  parries: number | null;
  levels: CupheadLevels;
}

export interface CupheadCoins {
  mugman: boolean;
  base: number;
  baseMap: number;
  dlc: number;
  dlcMap: number;
  money: number;
  spent: number;
  levels: Readonly<Record<string, number>>;
}

export type CupheadAchView = "medals" | "newest";

export interface CupheadEarned {
  id: string;
  earnedAtMs: number | null;
}

export interface CupheadAchievements {
  tracked: boolean;
  earned: CupheadEarned[];
}

export interface CupheadResults {
  mugman: boolean;
  levels: CupheadLevels;
}

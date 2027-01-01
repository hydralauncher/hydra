import type { SlotSection } from "../slot-game/slot-section";

export type HollowKnightWidgetType =
  | "g_hk_slots"
  | "g_hk_charms"
  | "g_hk_journal"
  | "g_hk_pantheons"
  | "g_hk_achievements"
  | "g_hk_achievement_icons"
  | "g_hk_map"
  | "g_hk_grubs";

export const HOLLOW_KNIGHT_WIDGET_TYPES: readonly HollowKnightWidgetType[] = [
  "g_hk_slots",
  "g_hk_charms",
  "g_hk_journal",
  "g_hk_pantheons",
  "g_hk_achievements",
  "g_hk_achievement_icons",
  "g_hk_map",
  "g_hk_grubs",
];

export const isHollowKnightType = (
  type: string
): type is HollowKnightWidgetType =>
  (HOLLOW_KNIGHT_WIDGET_TYPES as readonly string[]).includes(type);

export const isHollowKnightProfileType = (type: string) =>
  type === "g_hk_achievements" || type === "g_hk_achievement_icons";

export interface HollowKnightSlot {
  slot: number;
  hasStats: boolean;
  completionPercent: number;
  playTimeSeconds: number;
  permadeathMode: number;
}

export type HollowKnightSection = SlotSection;

export interface HkSlotCard {
  slot: number;
  empty: boolean;
  completionPercent: number;
  playTimeSeconds: number;
  permadeathMode: number;
  godseekerMode: boolean;
  maxMasks: number;
  geo: number;
  mapZone: string | null;
}

export interface HkSlots {
  slots: HkSlotCard[];
}

export interface HkCharm {
  number: number;
  id: string;
  owned: boolean;
  equipped: boolean;
  cost: number;
  new: boolean;
  broken: boolean;
}

export interface HkCharms {
  notches: number;
  notchesUsed: number;
  ownedCount: number;
  overcharmed: boolean;
  royalCharmState: number;
  equippedOrder: number[];
  list: HkCharm[];
}

export interface HkJournalEntry {
  id: string;
  killed: boolean;
  kills: number;
  killsRequired: number;
  killsLeft: number;
  notes: boolean;
  new: boolean;
}

export interface HkJournal {
  hasJournal: boolean;
  entriesCompleted: number;
  entriesTotal: number;
  notesCompleted: number;
  entries: HkJournalEntry[];
}

export interface HkPantheon {
  id: string;
  unlocked: boolean;
  completed: boolean;
  allBindings: boolean;
  noHits: boolean;
  boundNail: boolean;
  boundShell: boolean;
  boundCharms: boolean;
  boundSoul: boolean;
}

export interface HkRun {
  pantheon: string;
  timerSeconds: number;
  knightDamaged: boolean;
}

export interface HkGodhome {
  godseekerAwake: boolean;
  pantheons: HkPantheon[];
  lastRun: HkRun | null;
}

export interface HkAchievements {
  unlocked: { id: string; unlockedAt: number }[];
}

export interface HkMap {
  hasMap: boolean;
  areaMaps: string[];
  areasVisited: string[];
  mappedPercent: number;
  mapZone: string | null;
}

export interface HkGrubs {
  rescued: number;
}

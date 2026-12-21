export type BalatroWidgetType =
  | "g_bal_best"
  | "g_bal_best_mini"
  | "g_bal_jk1"
  | "g_bal_jk5"
  | "g_bal_hands"
  | "g_bal_decks"
  | "g_bal_col"
  | "g_bal_sum"
  | "g_bal_sum_strip"
  | "g_bal_shop"
  | "g_bal_cons"
  | "g_bal_stakes"
  | "g_bal_stakes_strip";

export const BALATRO_WIDGET_TYPES: readonly BalatroWidgetType[] = [
  "g_bal_best",
  "g_bal_best_mini",
  "g_bal_jk1",
  "g_bal_jk5",
  "g_bal_hands",
  "g_bal_decks",
  "g_bal_col",
  "g_bal_sum",
  "g_bal_sum_strip",
  "g_bal_shop",
  "g_bal_cons",
  "g_bal_stakes",
  "g_bal_stakes_strip",
];

export const isBalatroType = (type: string): type is BalatroWidgetType =>
  (BALATRO_WIDGET_TYPES as readonly string[]).includes(type);

export type BalatroState = "ok" | "no-stats" | "unlock-all" | "hidden";

export interface BalatroSlot {
  slot: number;
  hasStats: boolean;
  unlockAll: boolean;
  wins: number;
  rounds: number;
}

export interface BalatroSection {
  state: BalatroState;
  slot: number | null;
  assetsBaseUrl: string;
  data: Record<string, unknown> | null;
  slots: BalatroSlot[] | null;
}

export interface BalatroJoker {
  id: string;
  rarity: number;
  rounds: number;
  wins: number;
  losses: number;
  highestStakeWon: number;
}

export interface BalatroDeck {
  id: string;
  wins: number;
  losses: number;
  highestStakeWon: number;
}

export interface BalatroConsumable {
  id: string;
  set: "tarot" | "planet" | "spectral";
  count: number;
}

export interface BalatroHand {
  id: string;
  count: number;
  level?: number;
}

export interface BalatroStake {
  id: string;
  wins: number;
  losses: number;
}

export interface BalatroCategory {
  id: string;
  discovered: number;
  total: number;
}

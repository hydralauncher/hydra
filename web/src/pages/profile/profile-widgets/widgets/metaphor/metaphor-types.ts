export const METAPHOR_WIDGET_TYPES = [
  "g_metaphor_camp",
  "g_metaphor_date",
  "g_metaphor_virtues",
  "g_metaphor_items",
  "g_metaphor_followers",
  "g_metaphor_equipment",
  "g_metaphor_parameters",
  "g_metaphor_party",
  "g_metaphor_calendar",
  "g_metaphor_archetypes",
  "g_metaphor_quests",
  "g_metaphor_saves",
  "g_metaphor_ranking",
  "g_metaphor_battle",
] as const;

export type MetaphorWidgetType = (typeof METAPHOR_WIDGET_TYPES)[number];

export const isMetaphorType = (type: string): type is MetaphorWidgetType =>
  (METAPHOR_WIDGET_TYPES as readonly string[]).includes(type);

export interface FollowerInfo {
  id: number;
  name: string;
  arch: number;
  archName: string;
  bust: string;
}

export interface QuestInfo {
  t: Record<string, string[]>;
  f?: number;
}

export interface MetaphorTables {
  arch: Record<string, string>;
  thr: number[][];
  wt: Record<string, string>;
  followers: FollowerInfo[];
  sv: Record<string, unknown>;
}

export interface SaveRow {
  m: number;
  d: number;
  w: number;
  z: number;
  s: number;
  n: string;
  lv: number;
  df: number;
  p: string;
}

export interface MetaphorData extends MetaphorTables {
  saves: { save: object };
}

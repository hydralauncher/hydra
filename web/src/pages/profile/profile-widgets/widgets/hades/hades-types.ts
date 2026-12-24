export type HadesWidgetType =
  | "g_hades_save_slot"
  | "g_hades_last_escape"
  | "g_hades_deaths"
  | "g_hades_keepsakes"
  | "g_hades_mirror"
  | "g_hades_bonds"
  | "g_hades_arms"
  | "g_hades_records"
  | "g_hades_resources"
  | "g_hades_prophecies"
  | "g_hades_escapes"
  | "g_hades_fishing"
  | "g_hades_favorite_god"
  | "g_hades_god_speaks";

export const HADES_WIDGET_TYPES: readonly HadesWidgetType[] = [
  "g_hades_save_slot",
  "g_hades_last_escape",
  "g_hades_deaths",
  "g_hades_keepsakes",
  "g_hades_mirror",
  "g_hades_bonds",
  "g_hades_arms",
  "g_hades_records",
  "g_hades_resources",
  "g_hades_prophecies",
  "g_hades_escapes",
  "g_hades_fishing",
  "g_hades_favorite_god",
  "g_hades_god_speaks",
];

export const isHadesType = (type: string): type is HadesWidgetType =>
  (HADES_WIDGET_TYPES as readonly string[]).includes(type);

export interface HadesSlot {
  slot: number;
  hasStats: boolean;
  attempts: number;
  escapes: number;
  totalDarkness: number;
}

export interface HadesProfile {
  location: string;
  attempts: number;
  escapes: number;
  streak: number;
  heat: number;
  savedAt: number;
  godMode: boolean;
  darknessGained: number;
  totalDarkness: number;
  hellMode: boolean;
  deaths: number;
}

export type HadesGods = Record<string, number>;

export type HadesHeard = Record<string, string[]>;

export interface HadesMirrorRow {
  a: string;
  b: string;
  active: "a" | "b";
  ra: number;
  rb: number;
  ma: number;
  mb: number;
  open: boolean;
}

export interface HadesMirror {
  rows: HadesMirrorRow[];
  swap: boolean;
  darkness: number;
  keys: number;
}

export interface HadesBoon {
  id: string;
  rarity: string;
  from: string;
}

export interface HadesLastEscape {
  weapon: string;
  aspect: number;
  heat: number;
  target: number | null;
  time: number;
  keepsake: string | null;
  message?: string;
  boons: HadesBoon[];
  hammers: HadesBoon[];
}

export interface HadesKeepsake {
  id: string;
  npc: string;
  rank: number;
  max: number;
  owned: boolean;
  chambers: number;
  upgraded: boolean;
}

export interface HadesCompanion {
  id: string;
  npc: string;
  rank: number;
  max: number;
  owned: boolean;
}

export interface HadesKeepsakes {
  items: HadesKeepsake[];
  companions: HadesCompanion[];
}

export interface HadesBond {
  id: string;
  met: boolean;
  hearts: number;
  max: number;
  locked: number;
  super: number[];
  forged: boolean;
}

export interface HadesAspect {
  i: number;
  trait: string;
  level: number;
  max: number;
  unlocked: boolean;
}

export interface HadesArm {
  id: string;
  unlocked: boolean;
  aspects: HadesAspect[];
  equipped: number;
}

export interface HadesRecordWeapon {
  id: string;
  runs: number;
  clears: number;
  best: number | null;
  heat: number;
}

export interface HadesRecords {
  weapons: HadesRecordWeapon[];
  history: number;
}

export type HadesResources = Record<string, number>;

export interface HadesProphecy {
  id: string;
  status: string | null;
}

export interface HadesProphecies {
  total: number;
  items: HadesProphecy[];
}

export interface HadesFish {
  id: string;
  kind: string;
  n: number;
}

export interface HadesBiome {
  biome: string;
  fish: HadesFish[];
}

export type HadesFishing = HadesBiome[];

export interface HadesSample {
  profile: HadesProfile;
  gods: HadesGods;
  heard: HadesHeard;
  mirror: HadesMirror;
  lastEscape: HadesLastEscape | null;
  keepsakes: HadesKeepsakes;
  bonds: HadesBond[];
  arms: HadesArm[];
  records: HadesRecords;
  resources: HadesResources;
  prophecies: HadesProphecies;
  fishing: HadesFishing;
}

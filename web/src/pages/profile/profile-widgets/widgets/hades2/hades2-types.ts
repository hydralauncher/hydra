export type Hades2WidgetType =
  | "g_hades2_save_slot"
  | "g_hades2_arcana"
  | "g_hades2_grasp"
  | "g_hades2_insight"
  | "g_hades2_last_night"
  | "g_hades2_routes"
  | "g_hades2_fav_weapon"
  | "g_hades2_keepsakes"
  | "g_hades2_familiars"
  | "g_hades2_fav_familiar"
  | "g_hades2_favorite_god"
  | "g_hades2_gathering"
  | "g_hades2_records"
  | "g_hades2_rank";

export const HADES2_WIDGET_TYPES: readonly Hades2WidgetType[] = [
  "g_hades2_save_slot",
  "g_hades2_arcana",
  "g_hades2_grasp",
  "g_hades2_insight",
  "g_hades2_last_night",
  "g_hades2_routes",
  "g_hades2_fav_weapon",
  "g_hades2_keepsakes",
  "g_hades2_familiars",
  "g_hades2_fav_familiar",
  "g_hades2_favorite_god",
  "g_hades2_gathering",
  "g_hades2_records",
  "g_hades2_rank",
];

export const isHades2Type = (type: string): type is Hades2WidgetType =>
  (HADES2_WIDGET_TYPES as readonly string[]).includes(type);

export interface Hades2Slot {
  slot: number;
  hasStats: boolean;
  runs: number;
  clears: number;
  grasp: number;
}

export type Hades2Route = "underworld" | "surface";

export interface Hades2Profile {
  location: string;
  runs: number;
  clears: number;
  grasp: number;
  savedAt: number;
  godMode: boolean;
  trueEnding: boolean;
}

export interface Hades2RouteValues {
  underworld: number | null;
  surface: number | null;
}

export interface Hades2Routes {
  clears: { underworld: number; surface: number };
  fastest: Hades2RouteValues;
  fear: Hades2RouteValues;
}

export interface Hades2Boon {
  id: string;
  r: string;
  god: string;
}

export interface Hades2Night {
  route: Hades2Route;
  cleared: boolean;
  time: number;
  fear: number;
  weapon: string;
  aspect: string | null;
  boons: Hades2Boon[];
  hammers: string[];
  end: string;
  killedBy: string | null;
}

export interface Hades2Card {
  id: string;
  cost: number;
  on: boolean;
  eq: boolean;
  lv: number;
}

export interface Hades2Arcana {
  cards: Hades2Card[];
  grasp: number;
  used: number;
}

export interface Hades2Aspect {
  id: string;
  lv: number;
  uses: number;
  clears: number;
}

export interface Hades2Arm {
  id: string;
  on: boolean;
  runs: number;
  clears: number;
  kills: number;
  fastest: Hades2RouteValues;
  fear: Hades2RouteValues;
  aspects: Hades2Aspect[];
}

export interface Hades2Keepsake {
  id: string;
  on: boolean;
  lv: number;
  n: number;
  uses: number;
}

export interface Hades2Keepsakes {
  items: Hades2Keepsake[];
  equipped: string | null;
}

export interface Hades2Familiar {
  id: string;
  on: boolean;
  stats: Record<string, number>;
  ups: number;
}

export interface Hades2Familiars {
  items: Hades2Familiar[];
  equipped: string | null;
  costumes: Record<string, string>;
}

export interface Hades2GodBoon {
  id: string;
  n: number;
}

export interface Hades2Gather {
  harvest: number;
  shovel: number;
  pickaxe: number;
  fishing: number;
  exorcism: number;
  fishKinds: number;
}

export interface Hades2Records {
  kills: number;
  quests: number;
}

export interface Hades2Data {
  profile: Hades2Profile;
  routes: Hades2Routes;
  last: Hades2Night | null;
  arcana: Hades2Arcana;
  arms: Hades2Arm[];
  keepsakes: Hades2Keepsakes;
  familiars: Hades2Familiars;
  gods: Record<string, number>;
  godBoons: Record<string, Hades2GodBoon[]>;
  gather: Hades2Gather;
  records: Hades2Records;
  rank: number;
  badge: string | null;
}

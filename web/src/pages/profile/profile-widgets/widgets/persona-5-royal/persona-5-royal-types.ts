export const PERSONA_5_ROYAL_WIDGET_TYPES = [
  "g_persona_5_royal_card",
  "g_persona_5_royal_date",
  "g_persona_5_royal_playtime",
  "g_persona_5_royal_social",
  "g_persona_5_royal_confidants",
  "g_persona_5_royal_thieves",
  "g_persona_5_royal_persona",
  "g_persona_5_royal_calendar",
  "g_persona_5_royal_velvet",
  "g_persona_5_royal_calling",
  "g_persona_5_royal_run",
  "g_persona_5_royal_items",
  "g_persona_5_royal_journey",
  "g_persona_5_royal_saves",
  "g_persona_5_royal_awards",
] as const;

export type Persona5RoyalWidgetType =
  (typeof PERSONA_5_ROYAL_WIDGET_TYPES)[number];

export const isPersona5RoyalType = (
  type: string
): type is Persona5RoyalWidgetType =>
  (PERSONA_5_ROYAL_WIDGET_TYPES as readonly string[]).includes(type);

export interface Persona5RoyalTables {
  who: Record<string, string>;
  compTot: number;
  el?: Record<string, number>;
  names: { n: Record<string, string>; h: Record<string, string> };
  places: Record<string, string>;
  portraits?: Record<string, number[]>;
  ex: Record<string, unknown>;
  aw: { g: number[] } & Record<string, unknown>;
}

export interface PersonaCard {
  id: number;
  name: string;
  lv: number;
  trait: string;
  exp: number;
  skills: { name: string; el: number }[];
  stats: number[];
}

export interface SaveRow {
  slot: number;
  m: number;
  d: number;
  wd: string;
  t: string;
  loc: string;
  lv: number;
  sec: number;
  conf: number;
  party: number;
  money: number;
  diff: string;
  cycle: number;
  first: string;
}

export interface Persona5RoyalData extends Persona5RoyalTables {
  saves: { save: object };
  slots: { save: unknown[] };
}

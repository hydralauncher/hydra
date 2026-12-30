export const P3R_WIDGET_TYPES = [
  "g_p3r_hero",
  "g_p3r_today",
  "g_p3r_links",
  "g_p3r_compendium",
  "g_p3r_social",
  "g_p3r_items",
  "g_p3r_party",
  "g_p3r_persona",
  "g_p3r_calendar",
  "g_p3r_moon",
  "g_p3r_saves",
  "g_p3r_requests",
  "g_p3r_tartarus",
] as const;

export type P3RWidgetType = (typeof P3R_WIDGET_TYPES)[number];

export const P3R_STORIES = [1, 2] as const;
export const P3R_AIGIS = 2;

const TYPES = new Set<string>(P3R_WIDGET_TYPES);

export const isP3RType = (type: string) => TYPES.has(type);

const MAIN_ONLY = new Set<string>([
  "g_p3r_links",
  "g_p3r_calendar",
  "g_p3r_moon",
]);

export const isMainStoryType = (type: string) => MAIN_ONLY.has(type);

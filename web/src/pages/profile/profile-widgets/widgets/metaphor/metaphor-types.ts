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

export const NINE_SOLS_WIDGET_TYPES = [
  "g_nine_sols_record",
  "g_nine_sols_bosses",
  "g_nine_sols_deaths",
  "g_nine_sols_pace",
  "g_nine_sols_hours",
  "g_nine_sols_level",
  "g_nine_sols_jades",
  "g_nine_sols_loadout",
  "g_nine_sols_skills",
  "g_nine_sols_arrows",
  "g_nine_sols_heals",
  "g_nine_sols_qi",
  "g_nine_sols_nodes",
  "g_nine_sols_database",
] as const;

export type NineSolsWidgetType = (typeof NINE_SOLS_WIDGET_TYPES)[number];

export const isNineSolsType = (type: string): type is NineSolsWidgetType =>
  (NINE_SOLS_WIDGET_TYPES as readonly string[]).includes(type);

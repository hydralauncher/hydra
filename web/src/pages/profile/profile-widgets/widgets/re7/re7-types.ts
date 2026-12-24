export const RE7_WIDGET_TYPES = [
  "g_re7_everywhere",
  "g_re7_clock",
  "g_re7_coins",
  "g_re7_files",
  "g_re7_arsenal",
  "g_re7_ammo",
  "g_re7_knife",
  "g_re7_guards",
  "g_re7_healing",
  "g_re7_itembox",
  "g_re7_doors",
  "g_re7_health",
  "g_re7_restarts",
  "g_re7_twentyone",
  "g_re7_trumps",
  "g_re7_nightmare",
  "g_re7_birthday",
  "g_re7_foods",
] as const;

export type Re7WidgetType = (typeof RE7_WIDGET_TYPES)[number];

export const isRe7Type = (type: string): type is Re7WidgetType =>
  (RE7_WIDGET_TYPES as readonly string[]).includes(type);

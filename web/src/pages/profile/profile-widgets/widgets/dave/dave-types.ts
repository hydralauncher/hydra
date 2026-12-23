export const DAVE_WIDGET_TYPES = [
  "g_dave_log",
  "g_dave_depth",
  "g_dave_longest",
  "g_dave_haul",
  "g_dave_kills",
  "g_dave_bosses",
  "g_dave_alive",
  "g_dave_stars",
  "g_dave_fish",
  "g_dave_kaiju",
  "g_dave_profit",
  "g_dave_night",
  "g_dave_rank",
  "g_dave_staff",
  "g_dave_dishes",
  "g_dave_taste",
  "g_dave_arcade",
] as const;

export type DaveWidgetType = (typeof DAVE_WIDGET_TYPES)[number];

export const isDaveType = (type: string): type is DaveWidgetType =>
  (DAVE_WIDGET_TYPES as readonly string[]).includes(type);

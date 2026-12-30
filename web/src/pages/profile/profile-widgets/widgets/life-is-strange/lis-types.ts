export const LIS_WIDGET_TYPES = [
  "g_lis_journal",
  "g_lis_photos",
  "g_lis_choices",
  "g_lis_rewinds",
  "g_lis_characters",
  "g_lis_messages",
  "g_lis_scenes",
  "g_lis_episodes",
  "g_lis_alyssa",
  "g_lis_lisa",
] as const;

export type LisWidgetType = (typeof LIS_WIDGET_TYPES)[number];

export const isLisType = (type: string): type is LisWidgetType =>
  (LIS_WIDGET_TYPES as readonly string[]).includes(type);

export const LIS_GAME = "life-is-strange-remastered";

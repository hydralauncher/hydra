export const CYBERPUNK_WIDGET_TYPES = [
  "g_cyberpunk_scan",
  "g_cyberpunk_cyberware",
  "g_cyberpunk_perks",
  "g_cyberpunk_tarot",
  "g_cyberpunk_weapon",
  "g_cyberpunk_loadout",
  "g_cyberpunk_quest",
  "g_cyberpunk_stats",
  "g_cyberpunk_story",
  "g_cyberpunk_status",
  "g_cyberpunk_playtime",
  "g_cyberpunk_garage",
] as const;

export type CyberpunkWidgetType = (typeof CYBERPUNK_WIDGET_TYPES)[number];

export const isCyberpunkType = (type: string): type is CyberpunkWidgetType =>
  (CYBERPUNK_WIDGET_TYPES as readonly string[]).includes(type);

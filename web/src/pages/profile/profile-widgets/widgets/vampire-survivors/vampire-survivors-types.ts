export const VAMPIRE_SURVIVORS_WIDGET_TYPES = [
  "g_vampire_survivors_treasure",
  "g_vampire_survivors_survivor",
  "g_vampire_survivors_bestiary",
  "g_vampire_survivors_powerups",
  "g_vampire_survivors_arcanas",
  "g_vampire_survivors_stages",
  "g_vampire_survivors_results",
] as const;

export type VampireSurvivorsWidgetType =
  (typeof VAMPIRE_SURVIVORS_WIDGET_TYPES)[number];

export const isVampireSurvivorsType = (
  type: string
): type is VampireSurvivorsWidgetType =>
  (VAMPIRE_SURVIVORS_WIDGET_TYPES as readonly string[]).includes(type);

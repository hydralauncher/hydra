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

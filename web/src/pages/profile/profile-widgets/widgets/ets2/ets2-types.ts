export const ETS2_WIDGET_TYPES = ["g_ets2_map", "g_ets2_driver"] as const;

export type Ets2WidgetType = (typeof ETS2_WIDGET_TYPES)[number];

export const isEts2Type = (type: string): type is Ets2WidgetType =>
  (ETS2_WIDGET_TYPES as readonly string[]).includes(type);

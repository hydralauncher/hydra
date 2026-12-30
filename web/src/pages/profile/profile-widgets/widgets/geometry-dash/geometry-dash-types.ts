export const GEOMETRY_DASH_WIDGET_TYPES = [
  "g_gd_main_levels",
  "g_gd_profile",
  "g_gd_paths",
  "g_gd_icon_kit",
  "g_gd_rewards",
  "g_gd_my_levels",
] as const;

export type GeometryDashWidgetType =
  (typeof GEOMETRY_DASH_WIDGET_TYPES)[number];

export const isGeometryDashType = (
  type: string
): type is GeometryDashWidgetType =>
  (GEOMETRY_DASH_WIDGET_TYPES as readonly string[]).includes(type);

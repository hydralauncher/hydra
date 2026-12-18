import type { WidgetSettings } from "../layout/layout-document";

export type PlaytimeLook = "plain" | "dial";

export const readPlaytimeLook = (settings: WidgetSettings): PlaytimeLook =>
  settings.look === "dial" ? "dial" : "plain";

export const normalizePlaytimeSettings = (
  settings: WidgetSettings
): WidgetSettings => ({ look: readPlaytimeLook(settings) });

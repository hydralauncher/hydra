import type { WidgetSettings } from "../layout/layout-document";
import { readEnum } from "../layout/layout-rules";

export type PlaytimeLook = "plain" | "dial";

export const readPlaytimeLook = (settings: WidgetSettings): PlaytimeLook =>
  readEnum<PlaytimeLook>("playtime", "look", settings.look);

export const normalizePlaytimeSettings = (
  settings: WidgetSettings
): WidgetSettings => ({ look: readPlaytimeLook(settings) });

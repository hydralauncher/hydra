import type { WidgetSettings } from "../layout/layout-document";
import { readEnum } from "../layout/layout-rules";

export type LevelStyle = "plain" | "color" | "gradient";

export const readLevelStyle = (settings: WidgetSettings): LevelStyle =>
  readEnum<LevelStyle>("level", "style", settings.style);

export const normalizeLevelSettings = (
  settings: WidgetSettings
): WidgetSettings => ({ style: readLevelStyle(settings) });

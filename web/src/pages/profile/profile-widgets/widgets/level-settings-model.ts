import type { WidgetSettings } from "../layout/layout-document";

export const LEVEL_STYLES = ["plain", "color", "gradient"] as const;

export type LevelStyle = (typeof LEVEL_STYLES)[number];

export const readLevelStyle = (settings: WidgetSettings): LevelStyle =>
  LEVEL_STYLES.find((style) => style === settings.style) ?? "plain";

export const normalizeLevelSettings = (
  settings: WidgetSettings,
): WidgetSettings => ({ style: readLevelStyle(settings) });

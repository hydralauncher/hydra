import type { WidgetSettings } from "../layout/layout-document";

export interface WidgetSettingsProps {
  settings: WidgetSettings;
  size: { w: number; h: number };
  onChange: (patch: WidgetSettings) => void;
  say: (text: string) => void;
}

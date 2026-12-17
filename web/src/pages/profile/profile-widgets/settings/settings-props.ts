import type { WidgetSettings } from "../layout/layout-document";

export interface WidgetSettingsProps {
  settings: WidgetSettings;
  onChange: (patch: WidgetSettings) => void;
}

import type { WidgetSettings } from "../layout/layout-document";

export interface WidgetProps {
  settings: WidgetSettings;
  size: { w: number; h: number };
  isEditing: boolean;
}

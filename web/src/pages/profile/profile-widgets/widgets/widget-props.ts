import type { WidgetSettings } from "../layout/layout-document";

export interface WidgetProps {
  widgetId: string;
  settings: WidgetSettings;
  size: { w: number; h: number };
  savedWidth?: number;
  isEditing: boolean;
}

import {
  firstFit,
  fits,
  type GridRect,
  type PlacedWidget,
  type WidgetSize,
} from "./grid-model";
import {
  createWidgetId,
  withRect,
  type LayoutWidget,
  type WidgetType,
} from "./layout-document";
import { maxRows, maxWidgets } from "./layout-rules";
import { widgetSpec } from "../registry/widget-registry";

export type CellTarget = Pick<GridRect, "col" | "row">;

export const hasWidgetSlot = (placed: readonly PlacedWidget[]) =>
  placed.length < maxWidgets();

export const fitRect = (
  placed: readonly PlacedWidget[],
  sizes: readonly WidgetSize[],
  spot: CellTarget | null
): GridRect | null => {
  if (spot) {
    const size = sizes.find(([w, h]) => fits(placed, { ...spot, w, h }));
    if (size && spot.row + size[1] - 1 <= maxRows()) {
      return { ...spot, w: size[0], h: size[1] };
    }
  }
  for (const [w, h] of sizes) {
    const free = firstFit(placed, w, h);
    if (free.row + h - 1 <= maxRows()) return { ...free, w, h };
  }
  return null;
};

export const createWidget = (type: WidgetType, rect: GridRect): LayoutWidget =>
  withRect(
    {
      id: createWidgetId(type),
      type,
      pos: { col: 1, row: 1 },
      size: { w: 1, h: 1 },
      settingsVersion: 1,
      settings: { ...widgetSpec(type).defaultSettings },
    },
    rect
  );

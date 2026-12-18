import {
  GRID_COLUMNS,
  readingOrder,
  resolveOverlaps,
  type PlacedWidget,
  type WidgetSize,
} from "./grid-model";

export const SCHEMA_VERSION = 1;
export const MAX_ROWS = 20;
export const MAX_WIDGETS = 80;
export const WIDGET_ID_PATTERN = /^[A-Za-z0-9_-]{4,40}$/;
export const DEFAULT_HIGHLIGHT_COLOR = "#8a6cff";

export const WIDGET_TYPES = [
  "now",
  "favgames",
  "shots",
  "level",
  "playtime",
  "ach",
  "badges",
  "activity",
  "friends",
  "plat",
  "rev",
  "streak",
  "genres",
  "note",
  "coll",
] as const;

export type WidgetType = (typeof WIDGET_TYPES)[number];

export type WidgetSettings = Record<string, unknown>;

export interface LayoutWidget {
  id: string;
  type: WidgetType;
  pos: { col: number; row: number };
  size: { w: number; h: number };
  settingsVersion: 1;
  settings: WidgetSettings;
}

export interface LayoutDocument {
  schemaVersion: 1;
  columns: 4;
  widgets: LayoutWidget[];
}

export interface StoredLayout {
  version: number;
  highlightColor: string;
  layout: LayoutDocument;
}

export const toPlaced = (widget: LayoutWidget): PlacedWidget => ({
  id: widget.id,
  type: widget.type,
  col: widget.pos.col,
  row: widget.pos.row,
  w: widget.size.w,
  h: widget.size.h,
});

export const withRect = (
  widget: LayoutWidget,
  rect: { col: number; row: number; w: number; h: number }
): LayoutWidget => ({
  ...widget,
  pos: { col: rect.col, row: rect.row },
  size: { w: rect.w, h: rect.h },
});

export function repairLayout(widgets: readonly LayoutWidget[]) {
  const result = resolveOverlaps(widgets.map(toPlaced), MAX_ROWS);
  if (!result) return null;
  if (!result.moved) return { widgets, moved: 0 };
  const byId = new Map(result.widgets.map((placed) => [placed.id, placed]));
  return {
    widgets: widgets.map((widget) => {
      const placed = byId.get(widget.id);
      return placed ? withRect(widget, placed) : widget;
    }),
    moved: result.moved,
  };
}

export const createWidgetId = (type: WidgetType) =>
  `${type}-${Math.random().toString(36).slice(2, 8)}`;

export const isWidgetType = (value: unknown): value is WidgetType =>
  typeof value === "string" && WIDGET_TYPES.includes(value as WidgetType);

const isPositiveInt = (value: unknown): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= 1;

export const isHexColor = (value: unknown): value is string =>
  typeof value === "string" && /^#[0-9a-fA-F]{6}$/.test(value);

export interface WidgetShape {
  sizes: readonly WidgetSize[];
  singleton: boolean;
  defaultSettings: WidgetSettings;
  normalizeSettings: (settings: WidgetSettings) => WidgetSettings;
}

function largestFittingSize(
  sizes: readonly WidgetSize[],
  w: number,
  h: number
): WidgetSize | null {
  let best: WidgetSize | null = null;
  for (const size of sizes) {
    if (size[0] > w || size[1] > h) continue;
    if (!best || size[0] * size[1] > best[0] * best[1]) best = size;
  }
  return best;
}

export function sanitizeLayout(
  input: unknown,
  shapeOf: (type: WidgetType) => WidgetShape
): LayoutDocument | null {
  if (!input || typeof input !== "object") return null;
  const raw = input as Record<string, unknown>;
  if (raw.schemaVersion !== SCHEMA_VERSION || !Array.isArray(raw.widgets)) {
    return null;
  }
  const widgets: LayoutWidget[] = [];
  const ids = new Set<string>();
  const singletons = new Set<WidgetType>();
  for (const item of raw.widgets) {
    if (!item || typeof item !== "object") continue;
    const w = item as Record<string, unknown>;
    const pos = w.pos as Record<string, unknown> | undefined;
    const size = w.size as Record<string, unknown> | undefined;
    if (!isWidgetType(w.type)) continue;
    if (typeof w.id !== "string" || !WIDGET_ID_PATTERN.test(w.id)) continue;
    if (ids.has(w.id)) continue;
    if (!pos || !size) continue;
    if (![pos.col, pos.row, size.w, size.h].every(isPositiveInt)) continue;
    const shape = shapeOf(w.type);
    const col = pos.col as number;
    const row = pos.row as number;
    const fitted = largestFittingSize(
      shape.sizes,
      size.w as number,
      size.h as number
    );
    if (!fitted) continue;
    const [sw, sh] = fitted;
    if (col + sw - 1 > GRID_COLUMNS || row + sh - 1 > MAX_ROWS) continue;
    if (shape.singleton && singletons.has(w.type)) continue;
    ids.add(w.id);
    singletons.add(w.type);
    widgets.push({
      id: w.id,
      type: w.type,
      pos: { col, row },
      size: { w: sw, h: sh },
      settingsVersion: 1,
      settings: shape.normalizeSettings(
        w.settings && typeof w.settings === "object"
          ? (w.settings as WidgetSettings)
          : {}
      ),
    });
    if (widgets.length >= MAX_WIDGETS) break;
  }
  return { schemaVersion: 1, columns: 4, widgets };
}

export function buildDefaultLayout(
  shapeOf: (type: WidgetType) => WidgetShape
): LayoutDocument {
  const place = (
    type: WidgetType,
    col: number,
    row: number,
    w: number,
    h: number
  ): LayoutWidget => ({
    id: `${type}-main`,
    type,
    pos: { col, row },
    size: { w, h },
    settingsVersion: 1,
    settings: { ...shapeOf(type).defaultSettings },
  });
  return {
    schemaVersion: 1,
    columns: 4,
    widgets: [
      place("favgames", 1, 1, 2, 2),
      place("now", 3, 1, 2, 1),
      place("playtime", 3, 2, 1, 1),
      place("ach", 4, 2, 1, 1),
      place("activity", 1, 3, 2, 1),
      place("rev", 3, 3, 2, 1),
      place("badges", 1, 4, 4, 1),
      place("plat", 1, 5, 2, 1),
      place("streak", 3, 5, 1, 1),
      place("level", 4, 5, 1, 1),
    ],
  };
}

export function deriveMobileLayout(layout: LayoutDocument): LayoutWidget[] {
  const ordered = readingOrder(layout.widgets.map(toPlaced));
  const byId = new Map(layout.widgets.map((w) => [w.id, w]));
  let row = 1;
  const result: LayoutWidget[] = [];
  for (const placed of ordered) {
    const widget = byId.get(placed.id);
    if (!widget) continue;
    result.push({
      ...widget,
      pos: { col: 1, row },
      size: { w: 1, h: widget.size.h },
    });
    row += widget.size.h;
  }
  return result;
}

import {
  GRID_COLUMNS,
  readingOrder,
  resolveOverlaps,
  type PlacedWidget,
  type WidgetSize,
} from "./grid-model";
import { maxRows, type LayoutRules } from "./layout-rules";
import type { BalatroWidgetType } from "../widgets/balatro/balatro-types";
import type { CupheadWidgetType } from "../widgets/cuphead/cuphead-types";
import type { HollowKnightWidgetType } from "../widgets/hollow-knight/hollow-knight-types";
import type { Re4WidgetType } from "../widgets/re4/re4-types";
import type { DaveWidgetType } from "../widgets/dave/dave-types";
import type { HadesWidgetType } from "../widgets/hades/hades-types";
import type { Hades2WidgetType } from "../widgets/hades2/hades2-types";
import type { Re7WidgetType } from "../widgets/re7/re7-types";
import type { NineSolsWidgetType } from "../widgets/nine-sols/nine-sols-types";
import type { VampireSurvivorsWidgetType } from "../widgets/vampire-survivors/vampire-survivors-types";

export const DEFAULT_HIGHLIGHT_COLOR = "#8a6cff";

export type WidgetType =
  | "now"
  | "favgames"
  | "shots"
  | "level"
  | "playtime"
  | "ach"
  | "badges"
  | "activity"
  | "friends"
  | "plat"
  | "rev"
  | "streak"
  | "genres"
  | "note"
  | "music"
  | "case"
  | "coll"
  | BalatroWidgetType
  | CupheadWidgetType
  | HollowKnightWidgetType
  | Re4WidgetType
  | DaveWidgetType
  | HadesWidgetType
  | Hades2WidgetType
  | Re7WidgetType
  | NineSolsWidgetType
  | VampireSurvivorsWidgetType;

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
  const result = resolveOverlaps(widgets.map(toPlaced), maxRows());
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

const isPositiveInt = (value: unknown): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= 1;

export const isHexColor = (value: unknown): value is string =>
  typeof value === "string" && /^#[0-9a-fA-F]{6}$/.test(value);

export interface WidgetShape {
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
  rules: LayoutRules,
  shapeOf: (type: string) => WidgetShape | null
): LayoutDocument | null {
  if (!input || typeof input !== "object") return null;
  const raw = input as Record<string, unknown>;
  if (
    raw.schemaVersion !== rules.schemaVersion ||
    !Array.isArray(raw.widgets)
  ) {
    return null;
  }
  const idPattern = new RegExp(rules.widgetIdPattern);
  const widgets: LayoutWidget[] = [];
  const ids = new Set<string>();
  const singletons = new Set<string>();
  for (const item of raw.widgets) {
    if (!item || typeof item !== "object") continue;
    const w = item as Record<string, unknown>;
    const pos = w.pos as Record<string, unknown> | undefined;
    const size = w.size as Record<string, unknown> | undefined;
    if (typeof w.type !== "string") continue;
    const rule = rules.widgets[w.type];
    const shape = rule ? shapeOf(w.type) : null;
    if (!rule || !shape) continue;
    if (typeof w.id !== "string" || !idPattern.test(w.id)) continue;
    if (ids.has(w.id)) continue;
    if (!pos || !size) continue;
    if (![pos.col, pos.row, size.w, size.h].every(isPositiveInt)) continue;
    const col = pos.col as number;
    const row = pos.row as number;
    const fitted = largestFittingSize(
      rule.sizes,
      size.w as number,
      size.h as number
    );
    if (!fitted) continue;
    const [sw, sh] = fitted;
    if (col + sw - 1 > GRID_COLUMNS || row + sh - 1 > rules.maxRows) continue;
    if (rule.singleton && singletons.has(w.type)) continue;
    ids.add(w.id);
    singletons.add(w.type);
    widgets.push({
      id: w.id,
      type: w.type as WidgetType,
      pos: { col, row },
      size: { w: sw, h: sh },
      settingsVersion: 1,
      settings: shape.normalizeSettings(
        w.settings && typeof w.settings === "object"
          ? (w.settings as WidgetSettings)
          : {}
      ),
    });
    if (widgets.length >= rules.maxWidgets) break;
  }
  return { schemaVersion: 1, columns: 4, widgets };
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

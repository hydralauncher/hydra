export const GRID_COLUMNS = 4;
const MIN_ROWS = 4;
const SPARE_ROWS = 2;

export type WidgetSize = readonly [columns: number, rows: number];

export interface GridRect {
  col: number;
  row: number;
  w: number;
  h: number;
}

export interface PlacedWidget extends GridRect {
  id: string;
  type: string;
}

export type OverlapMap = Record<string, Set<string>>;

const key = (col: number, row: number) => `${col},${row}`;

export const sizeLabel = (w: number, h: number) => `${w}×${h}`;

export function occupied(widgets: readonly PlacedWidget[], except?: string) {
  const cells = new Set<string>();
  for (const widget of widgets) {
    if (widget.id === except) continue;
    for (let c = widget.col; c < widget.col + widget.w; c++) {
      for (let r = widget.row; r < widget.row + widget.h; r++) {
        cells.add(key(c, r));
      }
    }
  }
  return cells;
}

export function usedRows(widgets: readonly PlacedWidget[]) {
  return widgets.reduce((rows, w) => Math.max(rows, w.row + w.h - 1), 0);
}

export const offeredRows = (widgets: readonly PlacedWidget[], limit: number) =>
  Math.min(limit, Math.max(usedRows(widgets) + SPARE_ROWS, MIN_ROWS));

export function fits(
  widgets: readonly PlacedWidget[],
  rect: GridRect,
  except?: string
) {
  if (rect.col < 1 || rect.row < 1) return false;
  if (rect.col + rect.w - 1 > GRID_COLUMNS) return false;
  const cells = occupied(widgets, except);
  for (let c = rect.col; c < rect.col + rect.w; c++) {
    for (let r = rect.row; r < rect.row + rect.h; r++) {
      if (cells.has(key(c, r))) return false;
    }
  }
  return true;
}

const searchRows = (widgets: readonly PlacedWidget[], h: number) =>
  usedRows(widgets) + h + 1;

export function firstFit(
  widgets: readonly PlacedWidget[],
  w: number,
  h: number,
  except?: string
) {
  const rows = searchRows(widgets, h);
  for (let row = 1; row <= rows; row++) {
    for (let col = 1; col <= GRID_COLUMNS; col++) {
      if (fits(widgets, { col, row, w, h }, except)) return { col, row };
    }
  }
  return { col: 1, row: rows + 1 };
}

function fitFrom(
  widgets: readonly PlacedWidget[],
  w: number,
  h: number,
  start: { col: number; row: number }
) {
  const rows = searchRows(widgets, h);
  for (let row = start.row; row <= rows; row++) {
    const firstCol = row === start.row ? start.col : 1;
    for (let col = firstCol; col <= GRID_COLUMNS; col++) {
      if (fits(widgets, { col, row, w, h })) return { col, row };
    }
  }
  return { col: 1, row: rows + 1 };
}

export function packInOrder<T extends PlacedWidget>(items: readonly T[]): T[] {
  const packed: T[] = [];
  let start = { col: 1, row: 1 };
  for (const item of items) {
    start = fitFrom(packed, item.w, item.h, start);
    packed.push({ ...item, ...start });
  }
  return packed;
}

export function nearestFree(
  widgets: readonly PlacedWidget[],
  rect: GridRect,
  maxRows: number
) {
  const rows = Math.min(searchRows(widgets, rect.h), maxRows - rect.h + 1);
  let best: { col: number; row: number } | null = null;
  let bestDistance = Number.POSITIVE_INFINITY;
  for (let row = 1; row <= rows; row++) {
    for (let col = 1; col <= GRID_COLUMNS; col++) {
      if (!fits(widgets, { col, row, w: rect.w, h: rect.h })) continue;
      const distance =
        Math.abs(row - rect.row) * GRID_COLUMNS + Math.abs(col - rect.col);
      if (distance < bestDistance) {
        bestDistance = distance;
        best = { col, row };
      }
    }
  }
  return best;
}

export function overlaps(widgets: readonly PlacedWidget[]): OverlapMap {
  const at = new Map<string, string[]>();
  for (const widget of widgets) {
    for (let c = widget.col; c < widget.col + widget.w; c++) {
      for (let r = widget.row; r < widget.row + widget.h; r++) {
        const ids = at.get(key(c, r)) ?? [];
        ids.push(widget.id);
        at.set(key(c, r), ids);
      }
    }
  }
  const bad: OverlapMap = {};
  for (const ids of at.values()) {
    if (ids.length < 2) continue;
    for (const id of ids) {
      bad[id] ??= new Set();
      for (const other of ids) if (other !== id) bad[id].add(other);
    }
  }
  return bad;
}

export function resolveOverlaps(
  widgets: readonly PlacedWidget[],
  maxRows: number
) {
  const bad = overlaps(widgets);
  if (Object.keys(bad).length === 0) return { widgets, moved: 0 };
  const kept = widgets.filter((w) => !bad[w.id]);
  const queue = widgets
    .filter((w) => bad[w.id])
    .sort((a, b) => a.row - b.row || a.col - b.col);
  let moved = 0;
  for (const widget of queue) {
    if (fits(kept, widget)) {
      kept.push(widget);
      continue;
    }
    const spot = nearestFree(kept, widget, maxRows);
    if (!spot) return null;
    kept.push({ ...widget, ...spot });
    moved++;
  }
  const byId = new Map(kept.map((w) => [w.id, w]));
  return { widgets: widgets.map((w) => byId.get(w.id) ?? w), moved };
}

export function clampToGrid(rect: GridRect): GridRect {
  return {
    ...rect,
    col: Math.min(Math.max(rect.col, 1), GRID_COLUMNS - rect.w + 1),
    row: Math.max(rect.row, 1),
  };
}

export function readingOrder<T extends GridRect>(widgets: readonly T[]) {
  return widgets.slice().sort((a, b) => a.row - b.row || a.col - b.col);
}

import {
  GRID_COLUMNS,
  usedRows,
  type GridRect,
  type PlacedWidget,
} from "./grid-model";

const MAX_SNAP = 2;

export interface RoomPlan {
  rect: GridRect;
  moved: ReadonlyMap<string, GridRect>;
}

export type RoomChange = "move" | "resize" | "add";

type Way = "up" | "down" | "left" | "right";
type Moves = Map<string, GridRect>;

interface RoomRequest {
  placed: readonly PlacedWidget[];
  id: string | null;
  rect: GridRect;
  change: RoomChange;
  maxRows: number;
}

const BACK: Record<Way, Way> = {
  up: "down",
  down: "up",
  left: "right",
  right: "left",
};

const ASIDE: Record<Way, readonly Way[]> = {
  up: ["right", "left"],
  down: ["right", "left"],
  left: ["down", "up"],
  right: ["down", "up"],
};

const touches = (a: GridRect, b: GridRect) =>
  a.col < b.col + b.w &&
  b.col < a.col + a.w &&
  a.row < b.row + b.h &&
  b.row < a.row + a.h;

const distance = (a: GridRect, b: GridRect) =>
  Math.abs(a.col - b.col) + Math.abs(a.row - b.row);

const isInside = (rect: GridRect, rows: number) =>
  rect.col >= 1 &&
  rect.row >= 1 &&
  rect.col + rect.w - 1 <= GRID_COLUMNS &&
  rect.row + rect.h - 1 <= rows;

const rectAt = ({ w, h }: GridRect, col: number, row: number): GridRect => ({
  col,
  row,
  w,
  h,
});

function boundsOf(rects: readonly GridRect[]): GridRect {
  const col = Math.min(...rects.map((rect) => rect.col));
  const row = Math.min(...rects.map((rect) => rect.row));
  return {
    col,
    row,
    w: Math.max(...rects.map((rect) => rect.col + rect.w)) - col,
    h: Math.max(...rects.map((rect) => rect.row + rect.h)) - row,
  };
}

function wayFrom(origin: GridRect, group: GridRect, rect: GridRect): Way {
  const isBeside =
    group.col >= origin.col + origin.w || origin.col >= group.col + group.w;
  const isStacked =
    group.row >= origin.row + origin.h || origin.row >= group.row + group.h;
  const to = isBeside || isStacked ? group : rect;
  const right = to.col + to.w / 2 - origin.col - origin.w / 2;
  const down = to.row + to.h / 2 - origin.row - origin.h / 2;
  const isSideways =
    isBeside === isStacked ? Math.abs(right) > Math.abs(down) : isBeside;
  if (isSideways) return right > 0 ? "right" : "left";
  return down > 0 ? "down" : "up";
}

function clearOf(pusher: GridRect, rect: GridRect, way: Way): GridRect {
  switch (way) {
    case "down":
      return rectAt(rect, rect.col, pusher.row + pusher.h);
    case "up":
      return rectAt(rect, rect.col, pusher.row - rect.h);
    case "right":
      return rectAt(rect, pusher.col + pusher.w, rect.row);
    case "left":
      return rectAt(rect, pusher.col - rect.w, rect.row);
  }
}

const nearestFirst: Record<Way, (a: GridRect, b: GridRect) => number> = {
  down: (a, b) => a.row - b.row || a.col - b.col,
  up: (a, b) => b.row + b.h - a.row - a.h || a.col - b.col,
  right: (a, b) => a.col - b.col || a.row - b.row,
  left: (a, b) => b.col + b.w - a.col - a.w || a.row - b.row,
};

function push(
  others: readonly PlacedWidget[],
  rect: GridRect,
  way: Way,
  rows: number,
  isChained: boolean
): Moves | null {
  const moved: Moves = new Map();
  const inOrder = [...others].sort(nearestFirst[way]);
  const queue: { id: string | null; rect: GridRect }[] = [{ id: null, rect }];
  for (let next = queue.shift(); next; next = queue.shift()) {
    const { id, rect: pusher } = next;
    if (id !== null && moved.get(id) !== pusher) continue;
    for (const widget of inOrder) {
      const current = moved.get(widget.id) ?? widget;
      if (widget.id === id || !touches(current, pusher)) continue;
      if (!isChained && !touches(widget, rect)) return null;
      const pushed = clearOf(pusher, current, way);
      if (!isInside(pushed, rows)) return null;
      moved.set(widget.id, pushed);
      queue.push({ id: widget.id, rect: pushed });
    }
  }
  return moved;
}

function trade(
  others: readonly PlacedWidget[],
  rect: GridRect,
  origin: GridRect,
  rows: number
): Moves | null {
  const group = others.filter((widget) => touches(widget, rect));
  const still = others.filter((widget) => !touches(widget, rect));
  const bounds = boundsOf(group);
  const moved: Moves = new Map();
  for (const widget of group) {
    const next = rectAt(
      widget,
      widget.col + origin.col - bounds.col,
      widget.row + origin.row - bounds.row
    );
    if (!isInside(next, rows) || touches(next, rect)) return null;
    if (still.some((other) => touches(other, next))) return null;
    moved.set(widget.id, next);
  }
  return moved;
}

function snapsOf(
  rect: GridRect,
  origin: GridRect,
  blockers: readonly GridRect[],
  rows: number
) {
  const snaps = new Map<string, GridRect>();
  for (const blocker of blockers) {
    const cols = [rect.col, blocker.col, blocker.col + blocker.w - rect.w];
    const tops = [rect.row, blocker.row, blocker.row + blocker.h - rect.h];
    for (const col of cols) {
      for (const row of tops) {
        const snap = rectAt(rect, col, row);
        const shift = distance(snap, rect);
        if (shift === 0 || shift > MAX_SNAP || !isInside(snap, rows)) continue;
        if (!touches(snap, blocker) || distance(snap, origin) === 0) continue;
        snaps.set(`${col},${row}`, snap);
      }
    }
  }
  return [...snaps.values()].sort(
    (a, b) =>
      distance(a, rect) - distance(b, rect) || a.row - b.row || a.col - b.col
  );
}

function firstPlan(
  spots: readonly GridRect[],
  movesAt: (spot: GridRect) => Moves | null
): RoomPlan | null {
  for (const rect of spots) {
    const moved = movesAt(rect);
    if (moved) return { rect, moved };
  }
  return null;
}

export function makeRoom({
  placed,
  id,
  rect,
  change,
  maxRows,
}: Readonly<RoomRequest>): RoomPlan | null {
  if (!isInside(rect, maxRows)) return null;
  const origin = placed.find((widget) => widget.id === id) ?? null;
  const others = placed.filter((widget) => widget.id !== id);
  const blockers = others.filter((widget) => touches(widget, rect));
  if (blockers.length === 0) return { rect, moved: new Map() };

  if (change === "resize" && origin) {
    const isOnlyWider = rect.w > origin.w && rect.h <= origin.h;
    const ways: Way[] = isOnlyWider ? ["right", "down"] : ["down"];
    for (const way of ways) {
      const moved = push(others, rect, way, maxRows, true);
      if (moved) return { rect, moved };
    }
    return null;
  }

  const rows = Math.max(usedRows(placed), rect.row + rect.h - 1);
  const way = origin ? wayFrom(origin, boundsOf(blockers), rect) : "down";
  const pushTo = (spot: GridRect, to: Way) =>
    push(others, spot, to, origin ? rows : maxRows, false);

  const ahead = pushTo(rect, way);
  if (ahead) return { rect, moved: ahead };

  if (origin) {
    const spots = [rect, ...snapsOf(rect, origin, blockers, rows)];
    const past =
      firstPlan(spots, (spot) => pushTo(spot, BACK[way])) ??
      firstPlan(spots, (spot) => trade(others, spot, origin, rows));
    if (past) return past;
  }

  for (const side of ASIDE[way]) {
    const moved = pushTo(rect, side);
    if (moved) return { rect, moved };
  }
  return null;
}

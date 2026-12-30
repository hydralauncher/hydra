import {
  GRID_COLUMNS,
  offeredRows,
  usedRows,
  type GridRect,
  type PlacedWidget,
} from "./grid-model";

const SEARCH_STEPS = 4000;
const MAX_SNAP = 2;

export interface RoomPlan {
  rect: GridRect;
  moved: ReadonlyMap<string, GridRect>;
}

export type RoomChange = "move" | "resize" | "add";

interface RoomRequest {
  placed: readonly PlacedWidget[];
  id: string | null;
  rect: GridRect;
  change: RoomChange;
  maxRows: number;
}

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

const isCovered = (rect: GridRect, areas: readonly GridRect[]) => {
  for (let col = rect.col; col < rect.col + rect.w; col++) {
    for (let row = rect.row; row < rect.row + rect.h; row++) {
      const cell = { col, row, w: 1, h: 1 };
      if (!areas.some((area) => touches(area, cell))) return false;
    }
  }
  return true;
};

function rehome(
  blockers: readonly PlacedWidget[],
  taken: readonly GridRect[],
  rows: number,
  isAllowed: (rect: GridRect) => boolean
) {
  const queue = blockers
    .map((widget) => {
      const spots: GridRect[] = [];
      for (let row = 1; row <= rows - widget.h + 1; row++) {
        for (let col = 1; col <= GRID_COLUMNS - widget.w + 1; col++) {
          const spot = rectAt(widget, col, row);
          if (isAllowed(spot) && !taken.some((rect) => touches(rect, spot))) {
            spots.push(spot);
          }
        }
      }
      spots.sort((a, b) => distance(a, widget) - distance(b, widget));
      return { widget, spots };
    })
    .sort(
      (a, b) =>
        b.widget.w * b.widget.h - a.widget.w * a.widget.h ||
        a.widget.row - b.widget.row ||
        a.widget.col - b.widget.col
    );

  let steps = 0;
  let best: Map<string, GridRect> | null = null;
  let bestTravel = Number.POSITIVE_INFINITY;
  const chosen: GridRect[] = [];

  const visit = (index: number, travel: number) => {
    if (travel >= bestTravel) return;
    if (index === queue.length) {
      bestTravel = travel;
      best = new Map(queue.map(({ widget }, i) => [widget.id, chosen[i]]));
      return;
    }
    const { widget, spots } = queue[index];
    for (const spot of spots) {
      if (steps++ > SEARCH_STEPS) return;
      if (chosen.some((rect) => touches(rect, spot))) continue;
      chosen.push(spot);
      visit(index + 1, travel + distance(spot, widget));
      chosen.pop();
    }
  };
  visit(0, 0);
  return best as Map<string, GridRect> | null;
}

function slide(
  others: readonly PlacedWidget[],
  rect: GridRect,
  rows: number,
  direction: "up" | "down"
) {
  const moved = new Map<string, GridRect>();
  const queue: { id: string | null; rect: GridRect }[] = [{ id: null, rect }];
  for (let next = queue.shift(); next; next = queue.shift()) {
    const { id, rect: pusher } = next;
    if (id !== null && moved.get(id) !== pusher) continue;
    for (const widget of others) {
      const current = moved.get(widget.id) ?? widget;
      if (widget.id === id || !touches(current, pusher)) continue;
      const row =
        direction === "down" ? pusher.row + pusher.h : pusher.row - current.h;
      const pushed = rectAt(current, current.col, row);
      if (!isInside(pushed, rows)) return null;
      moved.set(widget.id, pushed);
      queue.push({ id: widget.id, rect: pushed });
    }
  }
  return moved;
}

function gentlest(
  others: readonly PlacedWidget[],
  options: readonly (Map<string, GridRect> | null)[]
) {
  const byId = new Map(others.map((widget) => [widget.id, widget]));
  let best: Map<string, GridRect> | null = null;
  let bestCost: number[] = [];
  for (const moved of options) {
    if (!moved) continue;
    const travels = [...moved].map(([id, rect]) =>
      distance(rect, byId.get(id) ?? rect)
    );
    const cost = [
      usedRows(others.map((w) => ({ ...w, ...moved.get(w.id) }))),
      Math.max(...travels),
      travels.reduce((sum, travel) => sum + travel, 0),
    ];
    const lead = cost.findIndex((value, i) => value !== bestCost[i]);
    if (!best || (lead >= 0 && cost[lead] < bestCost[lead])) {
      best = moved;
      bestCost = cost;
    }
  }
  return best;
}

function snapsTo(
  rect: GridRect,
  origin: GridRect | null,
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
        if (!touches(snap, blocker)) continue;
        if (origin && distance(snap, origin) === 0) continue;
        snaps.set(`${col},${row}`, snap);
      }
    }
  }
  return [...snaps.values()].sort(
    (a, b) => distance(a, rect) - distance(b, rect)
  );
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
  const blockersOf = (spot: GridRect) =>
    others.filter((widget) => touches(widget, spot));

  const blockers = blockersOf(rect);
  if (blockers.length === 0) return { rect, moved: new Map() };

  const rows = Math.min(
    maxRows,
    Math.max(
      change === "move" ? usedRows(placed) : offeredRows(placed, maxRows),
      rect.row + rect.h - 1
    )
  );
  const spots = [
    rect,
    ...(change === "resize" ? [] : snapsTo(rect, origin, blockers, rows)),
  ];

  if (origin) {
    for (const spot of spots) {
      const inTheWay = blockersOf(spot);
      const still = others.filter((widget) => !inTheWay.includes(widget));
      const moved = rehome(inTheWay, [spot, ...still], rows, (next) =>
        isCovered(next, [origin, ...inTheWay])
      );
      if (moved) return { rect: spot, moved };
    }
  }

  for (const spot of spots) {
    const inTheWay = blockersOf(spot);
    const still = others.filter((widget) => !inTheWay.includes(widget));
    const moved = gentlest(others, [
      slide(others, spot, rows, "down"),
      slide(others, spot, rows, "up"),
      rehome(inTheWay, [spot, ...still], rows, () => true),
    ]);
    if (moved) return { rect: spot, moved };
  }
  return null;
}

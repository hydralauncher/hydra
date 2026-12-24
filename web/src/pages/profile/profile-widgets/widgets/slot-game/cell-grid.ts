export interface CellGrid {
  columns: number;
  scale: number;
}

/** The columns that give `count` equal cells their largest scale in a box. */
export function fitCells(
  count: number,
  cell: { w: number; h: number },
  gap: { x: number; y: number },
  area: { w: number; h: number }
): CellGrid {
  let best: CellGrid = { columns: 1, scale: 0 };
  for (let columns = 1; columns <= count; columns++) {
    const rows = Math.ceil(count / columns);
    const scale = Math.min(
      (area.w - gap.x * (columns - 1)) / columns / cell.w,
      (area.h - gap.y * (rows - 1)) / rows / cell.h
    );
    if (scale > best.scale) best = { columns, scale };
  }
  return best;
}

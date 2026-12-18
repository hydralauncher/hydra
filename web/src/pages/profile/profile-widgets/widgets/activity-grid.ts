export interface ActivityGrid {
  cell: number;
  gap: number;
  columns: number;
  offset: number;
}

const DAYS = 7;
const MIN_CELL = 6;
const MAX_CELL = 18;
const GAP_RATIO = 0.25;
const MIN_GAP = 2;

const gapFor = (cell: number) =>
  Math.max(MIN_GAP, Math.round(cell * GAP_RATIO));

const heightOf = (cell: number) => DAYS * cell + (DAYS - 1) * gapFor(cell);

export function fitActivityGrid(
  width: number,
  height: number,
  maxColumns: number
): ActivityGrid {
  let cell = MAX_CELL;
  while (cell > MIN_CELL && heightOf(cell) > height) cell--;
  const gap = gapFor(cell);
  const columns = Math.max(
    0,
    Math.min(maxColumns, Math.floor((width + gap) / (cell + gap)))
  );
  const used = columns > 0 ? columns * (cell + gap) - gap : 0;
  return {
    cell,
    gap,
    columns,
    offset: Math.max(0, Math.floor((width - used) / 2)),
  };
}

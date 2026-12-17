export interface ShelfLayout {
  rowHeight: number;
  coverWidth: number;
  coverHeight: number;
  perRow: number;
  gap: number;
}

const HEAD = 32;
const PLANK = 12;
const TOP = 8;
const ROW_GAP = 8;

export function fitShelves(
  width: number,
  height: number,
  rows: number,
): ShelfLayout {
  const innerHeight = height - HEAD;
  const rowHeight = Math.floor((innerHeight - (rows - 1) * ROW_GAP) / rows);
  const coverHeight = Math.max(40, rowHeight - PLANK - TOP);
  const coverWidth = Math.round((coverHeight * 2) / 3);
  const slot = coverWidth + 10;
  const perRow = Math.max(1, Math.floor((width - 30 + 10) / (slot + 10)));
  const gap =
    perRow > 1
      ? Math.max(
          10,
          Math.floor((width - 30 - perRow * (coverWidth + 4)) / (perRow - 1)),
        )
      : 10;
  return { rowHeight, coverWidth, coverHeight, perRow, gap };
}

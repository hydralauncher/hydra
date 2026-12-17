export interface ActivityGrid {
  cell: number;
  gap: number;
  columns: number;
  offset: number;
}

const DAYS = 7;

export function fitActivityGrid(width: number, height: number): ActivityGrid {
  let best: (ActivityGrid & { left: number }) | null = null;

  for (const gap of [3, 4]) {
    for (let cell = 6; DAYS * cell + (DAYS - 1) * gap <= height; cell++) {
      const columns = Math.floor((width + gap) / (cell + gap));
      const left = width - (columns * cell + (columns - 1) * gap);
      if (
        !best ||
        left < best.left ||
        (left === best.left && cell > best.cell)
      ) {
        best = { cell, gap, columns, left, offset: Math.floor(left / 2) };
      }
    }
  }

  return (
    best ?? { cell: 6, gap: 3, columns: Math.floor((width + 3) / 9), offset: 0 }
  );
}

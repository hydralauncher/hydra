export interface Tile {
  x: number;
  y: number;
  w: number;
  h: number;
}

export function mosaic(n: number, wide: boolean, end = false): Tile[] {
  if (n <= 0) return [];
  if (n === 1) return [{ x: 0, y: 0, w: 100, h: 100 }];
  if (n === 2) {
    return wide
      ? [
          { x: 0, y: 0, w: 50, h: 100 },
          { x: 50, y: 0, w: 50, h: 100 },
        ]
      : [
          { x: 0, y: 0, w: 100, h: 50 },
          { x: 0, y: 50, w: 100, h: 50 },
        ];
  }
  if (n === 4) {
    return [
      { x: 0, y: 0, w: 50, h: 50 },
      { x: 50, y: 0, w: 50, h: 50 },
      { x: 0, y: 50, w: 50, h: 50 },
      { x: 50, y: 50, w: 50, h: 50 },
    ];
  }
  const m = n - 1;
  const big = wide
    ? { x: end ? 50 : 0, y: 0, w: 50, h: 100 }
    : { x: 0, y: end ? 50 : 0, w: 100, h: 50 };
  const rest = wide
    ? { x: end ? 0 : 50, y: 0, w: 50, h: 100 }
    : { x: 0, y: end ? 0 : 50, w: 100, h: 50 };
  const out: Tile[] = [big];
  if (m <= 3) {
    for (let i = 0; i < m; i++) {
      out.push(
        wide
          ? {
              x: rest.x,
              y: rest.y + (rest.h * i) / m,
              w: rest.w,
              h: rest.h / m,
            }
          : {
              x: rest.x + (rest.w * i) / m,
              y: rest.y,
              w: rest.w / m,
              h: rest.h,
            },
      );
    }
    return out;
  }
  const lines = Math.ceil(m / 2);
  for (let i = 0; i < m; i++) {
    const line = Math.floor(i / 2);
    const pos = i % 2;
    const last = i === m - 1 && m % 2 === 1;
    if (wide) {
      out.push({
        x: rest.x + (last ? 0 : (pos * rest.w) / 2),
        y: rest.y + (rest.h * line) / lines,
        w: last ? rest.w : rest.w / 2,
        h: rest.h / lines,
      });
    } else {
      out.push({
        x: rest.x + (rest.w * line) / lines,
        y: rest.y + (last ? 0 : (pos * rest.h) / 2),
        w: rest.w / lines,
        h: last ? rest.h : rest.h / 2,
      });
    }
  }
  return out;
}

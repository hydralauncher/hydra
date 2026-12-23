export type Point = readonly [x: number, y: number];
export type Quad = readonly [Point, Point, Point, Point];

export function quadMatrix(w: number, h: number, quad: Quad): number[] {
  const [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = quad;
  const dx1 = x1 - x2;
  const dx2 = x3 - x2;
  const dy1 = y1 - y2;
  const dy2 = y3 - y2;
  const sx = x0 - x1 + x2 - x3;
  const sy = y0 - y1 + y2 - y3;
  const den = dx1 * dy2 - dx2 * dy1;
  const g = (sx * dy2 - dx2 * sy) / den;
  const k = (dx1 * sy - sx * dy1) / den;
  const a = x1 - x0 + g * x1;
  const b = x3 - x0 + k * x3;
  const d = y1 - y0 + g * y1;
  const e = y3 - y0 + k * y3;
  // prettier-ignore
  return [
    a / w, d / w, 0, g / w,
    b / h, e / h, 0, k / h,
    0, 0, 1, 0,
    x0, y0, 0, 1,
  ];
}

/**
 * The flat (2D) transform that lays a `w` by `h` box over a quad. A slight
 * taper is lost, but browsers draw it sharp: a 3D one becomes a layer that is
 * drawn first and bent after, which blurs it.
 */
export function flatMatrix(w: number, h: number, quad: Quad): string {
  const [a, b, c, d] = quad;
  const axis = (i: 0 | 1) => {
    const across = (b[i] - a[i] + c[i] - d[i]) / 2;
    const down = (d[i] - a[i] + c[i] - b[i]) / 2;
    const center = (a[i] + b[i] + c[i] + d[i]) / 4;
    return [across / w, down / h, center - (across + down) / 2];
  };
  const [xx, xy, x] = axis(0);
  const [yx, yy, y] = axis(1);
  const values = [xx, yx, xy, yy, x, y].map((n) => n.toFixed(6));
  return `matrix(${values.join(",")})`;
}

export function mapPoint(m: readonly number[], x: number, y: number): Point {
  const w = m[3] * x + m[7] * y + m[15];
  return [(m[0] * x + m[4] * y + m[12]) / w, (m[1] * x + m[5] * y + m[13]) / w];
}

export interface DialTick {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  opacity: number;
}

export function dialTicks(
  width: number,
  height: number,
  isTall: boolean
): DialTick[] {
  if (width <= 0 || height <= 0) return [];
  const top = isTall ? 60 : 46;
  const rise = height + 2 - top;
  const half = width / 2 + 2;
  const radius = (half * half + rise * rise) / (2 * rise);
  const cx = width / 2;
  const cy = top + radius;
  const scale = Math.min(1.5, Math.max(0.9, height / 168));
  const edge = Math.asin(Math.min(1, Math.max(0, (cy - height - 2) / radius)));
  const step = (15 * scale) / radius;
  const span = Math.PI / 2 - edge;
  const ticks: DialTick[] = [];

  for (
    let angle = Math.PI / 2 - Math.floor(span / step) * step;
    angle <= Math.PI - edge + 1e-6;
    angle += step
  ) {
    const isMajor =
      Math.abs(Math.round((angle - Math.PI / 2) / step)) % 4 === 0;
    const length = (isMajor ? 16 : 10) * scale;
    const cos = Math.cos(angle);
    const sin = Math.sin(angle);
    const fade = Math.abs(angle - Math.PI / 2) / span;
    ticks.push({
      x1: cx + cos * radius,
      y1: cy - sin * radius,
      x2: cx + cos * (radius - length),
      y2: cy - sin * (radius - length),
      opacity: (isMajor ? 0.95 : 0.55) * (1 - fade * 0.45),
    });
  }

  return ticks;
}

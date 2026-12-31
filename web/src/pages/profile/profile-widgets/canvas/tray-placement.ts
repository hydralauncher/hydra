export interface AreaSize {
  width: number;
  height: number;
}

export interface AreaRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type TraySide = "left" | "right";

export interface TrayPlace {
  x: number;
  y: number;
  h: number;
  side: TraySide;
}

export const TRAY_WIDTH = 356;
const TRAY_HEIGHT = 540;
const MEDIA_HEIGHTS = { avatar: TRAY_HEIGHT, banner: 644 };
const TRAY_SHORT_HEIGHT = 420;
const TRAY_MIN_HEIGHT = 280;
const SIDE_MARGIN = 16;
const BAR_SPACE = 92;
const MIN_TOP = 8;
const LAST_TOP = SIDE_MARGIN - 1;
const STEP = 24;
const KEEP_MARGIN = 8;
const KEEP_COST = 12;
const DISTANCE_COST = 0.35;
const LEFT_COST = 0.06;
const SHORT_COST = 0.12;
const COVERED_SHARE = 0.06;
const HEADER_HEIGHT = 72;
const HEADER_COST = 2;

const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value));

const overlapArea = (a: AreaRect, b: AreaRect) =>
  Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) *
  Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));

const grow = ({ x, y, w, h }: AreaRect, by: number): AreaRect => ({
  x: x - by,
  y: y - by,
  w: w + by * 2,
  h: h + by * 2,
});

const hidesHeader = (box: AreaRect, { x, y, w, h }: AreaRect) =>
  overlapArea(box, {
    x: x + KEEP_MARGIN,
    y,
    w: w - KEEP_MARGIN * 2,
    h: Math.min(h, HEADER_HEIGHT),
  }) > 0;

export function placeTray(
  area: AreaSize,
  widgets: readonly AreaRect[],
  keep: AreaRect | null
): TrayPlace {
  const w = TRAY_WIDTH;
  const bottom = area.height - BAR_SPACE;
  const tall = Math.max(
    TRAY_MIN_HEIGHT,
    Math.min(TRAY_HEIGHT, bottom - SIDE_MARGIN)
  );
  const sides: [TraySide, number][] = [
    ["right", area.width - w - SIDE_MARGIN],
    ["left", SIDE_MARGIN],
  ];
  const kept = keep && grow(keep, KEEP_MARGIN);
  const wanted = kept ? kept.y + kept.h / 2 : bottom;
  let best: TrayPlace | null = null;
  let lowest = Infinity;

  const short = Math.min(TRAY_SHORT_HEIGHT, tall);
  const heights = [tall, short];
  for (let h = short; h > TRAY_MIN_HEIGHT;) {
    h = Math.max(TRAY_MIN_HEIGHT, h - STEP);
    heights.push(h);
  }

  for (const h of heights) {
    const isLastResort = h < short;
    if (isLastResort && !(keep && best && hidesHeader({ ...best, w }, keep))) {
      break;
    }
    for (const [side, x] of sides) {
      let y = Math.max(MIN_TOP, bottom - h);
      do {
        const box = { x, y, w, h };
        const hidden = widgets.reduce(
          (sum, widget) => sum + overlapArea(box, widget),
          0
        );
        const near = kept ? y + h / 2 : y + h;
        const cost =
          hidden / (w * h) +
          (kept ? (overlapArea(box, kept) / (w * h)) * KEEP_COST : 0) +
          (keep && hidesHeader(box, keep) ? HEADER_COST : 0) +
          (Math.abs(near - wanted) / area.height) * DISTANCE_COST +
          (side === "left" ? LEFT_COST : 0) +
          (h === tall ? 0 : SHORT_COST);
        if (!best || cost < lowest) {
          lowest = cost;
          best = {
            x: Math.round(x),
            y: Math.round(y),
            h: Math.round(h),
            side,
          };
        }
        y -= STEP;
      } while (y >= LAST_TOP);
    }
  }

  return best ?? { x: SIDE_MARGIN, y: MIN_TOP, h: tall, side: "left" };
}

export function placeBeside(
  area: AreaSize,
  top: number,
  media: keyof typeof MEDIA_HEIGHTS
): TrayPlace {
  const bottom = area.height - BAR_SPACE;
  const y = Math.max(MIN_TOP, top + SIDE_MARGIN, bottom - MEDIA_HEIGHTS[media]);
  return {
    x: Math.round(area.width - TRAY_WIDTH - SIDE_MARGIN),
    y: Math.round(Math.min(y, Math.max(MIN_TOP, bottom - TRAY_MIN_HEIGHT))),
    h: Math.round(Math.max(TRAY_MIN_HEIGHT, bottom - y)),
    side: "right",
  };
}

export const covers = (box: AreaRect, keep: AreaRect) =>
  overlapArea(box, keep) > keep.w * keep.h * COVERED_SHARE ||
  hidesHeader(box, keep);

export function clampTray(area: AreaSize, box: AreaRect): AreaRect {
  const w = Math.min(box.w, area.width);
  const h = Math.min(box.h, area.height);
  return {
    x: clamp(box.x, 0, area.width - w),
    y: clamp(box.y, 0, area.height - h),
    w,
    h,
  };
}

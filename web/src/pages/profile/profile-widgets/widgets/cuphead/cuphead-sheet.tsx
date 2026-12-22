import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import cn from "classnames";
import type { GameArt } from "../slot-game/game-art";

type Band = readonly [number, number];
type Edges = readonly [number, number, number, number];

export interface SheetSpec {
  id: string;
  size: readonly [number, number];
  crop: Edges;
  inset: Edges;
  xs: readonly Band[];
  ys: Band;
  minHeight: number;
  grain?: {
    frame: readonly [number, number];
    seams: readonly [number, number];
    rows: readonly [number, number];
    columns: readonly [number, number];
    iconsTop: number;
    sample: readonly [number, number, number, number];
  };
  lower?: { from: number; xs: readonly Band[] };
  frame?: Frame & { margin: number; thickness: number };
}

export interface Frame {
  id: string;
  from: readonly [number, number, number, number];
  width: number;
}

export interface Area {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface SheetMetrics {
  scale: number;
  width: number;
  height: number;
  extraX: number;
  extraY: number;
  area: Area;
}

export const BLUE_FRAME: Frame = {
  id: "dc_bg",
  from: [26, 28, 567, 640],
  width: 13,
};

export const CUPHEAD_SHEETS = {
  blank: {
    id: "card_blank",
    size: [582, 663],
    crop: [10, 8, 11, 9],
    inset: [32, 32, 40, 32],
    xs: [
      [40, 250],
      [330, 540],
    ],
    ys: [45, 605],
    minHeight: 280,
  },
  pause: {
    id: "card_pause",
    size: [512, 296],
    crop: [5, 8, 8, 6],
    inset: [18, 24, 54, 24],
    xs: [
      [95, 160],
      [348, 378],
    ],
    ys: [30, 225],
    minHeight: 270,
  },
  death: {
    id: "dc_bg",
    size: [595, 668],
    crop: [13, 15, 12, 14],
    inset: [52, 56, 84, 56],
    xs: [
      [118, 198],
      [392, 430],
    ],
    ys: [60, 585],
    minHeight: 330,
  },
  selection: {
    id: "sl_bg",
    size: [595, 586],
    crop: [19, 16, 12, 12],
    inset: [48, 44, 74, 44],
    frame: { ...BLUE_FRAME, margin: 8, thickness: 11 },
    xs: [
      [96, 178],
      [412, 440],
    ],
    ys: [45, 505],
    minHeight: 300,
  },
} satisfies Record<string, SheetSpec>;

export interface Patch {
  from: readonly [number, number, number, number];
  to: readonly [number, number];
}

const images = new Map<string, Promise<HTMLImageElement>>();

export function loadImage(src: string) {
  let image = images.get(src);
  if (!image) {
    image = new Promise<HTMLImageElement>((resolve, reject) => {
      const element = new Image();
      element.onload = () => resolve(element);
      element.onerror = () => {
        images.delete(src);
        reject(new Error(src));
      };
      element.src = src;
    });
    images.set(src, image);
  }
  return image;
}

interface Cut {
  from: number;
  length: number;
  size: number;
  flip: boolean;
}

const still = (from: number, length: number): Cut => ({
  from,
  length,
  size: length,
  flip: false,
});

function tiles(from: number, length: number, size: number): Cut[] {
  const count = Math.max(1, 2 * Math.floor((size / length - 1) / 2 + 0.8) + 1);
  const each = Math.max(0, size) / (size > length ? count : 1);
  return Array.from({ length: size > length ? count : 1 }, (_, index) => ({
    from,
    length,
    size: each,
    flip: index % 2 === 1,
  }));
}

function cuts(
  start: number,
  end: number,
  bands: readonly Band[],
  extra: number
): Cut[] {
  const list: Cut[] = [];
  let at = start;
  for (const [from, to] of bands) {
    list.push(
      still(at, from - at),
      ...tiles(from, to - from, to - from + extra / bands.length)
    );
    at = to;
  }
  list.push(still(at, end - at));
  return list;
}

function splitAt(list: readonly Cut[], at: number): Cut[] {
  return list.flatMap((cut) =>
    cut.from < at && at < cut.from + cut.length && cut.size === cut.length
      ? [still(cut.from, at - cut.from), still(at, cut.from + cut.length - at)]
      : [cut]
  );
}

function edges(list: readonly Cut[], scale: number) {
  let total = 0;
  const marks = [0];
  for (const cut of list) {
    total += cut.size * scale;
    marks.push(Math.round(total));
  }
  return marks;
}

interface Row extends Cut {
  columns: Cut[];
}

interface Layout extends SheetMetrics {
  rows: Row[];
  cutRight: number;
}

function layoutOf(
  spec: SheetSpec,
  item: { w: number; h: number },
  width: number,
  height: number
): Layout {
  const [cropTop, cropRight, cropBottom, cropLeft] = spec.crop;
  const [top, right, bottom, left] = spec.inset;
  const cutWidth = item.w - cropLeft - cropRight;
  const cutHeight = item.h - cropTop - cropBottom;
  const scale = Math.min(width / cutWidth, height / spec.minHeight);
  const extraX = Math.max(0, width / scale - cutWidth);
  const extraY = height / scale - cutHeight;
  const area = {
    left: (left - cropLeft) * scale,
    top: (top - cropTop) * scale,
    width: width - (left - cropLeft + right - cropRight) * scale,
    height: height - (top - cropTop + bottom - cropBottom) * scale,
  };
  const columns = (xs: readonly Band[]) =>
    cuts(cropLeft, item.w - cropRight, xs, extraX);
  const upper = columns(spec.xs);
  const lower = spec.lower ? columns(spec.lower.xs) : upper;
  const from = spec.lower?.from ?? item.h;
  const rows = splitAt(
    cuts(cropTop, item.h - cropBottom, [spec.ys], extraY),
    from
  ).map((row) => ({ ...row, columns: row.from < from ? upper : lower }));
  return {
    scale,
    width,
    height,
    extraX,
    extraY,
    area,
    rows,
    cutRight: item.w - cropRight,
  };
}

function paint(
  canvas: HTMLCanvasElement,
  image: HTMLImageElement,
  spec: SheetSpec,
  layout: Layout,
  patch?: Patch,
  border?: CanvasImageSource | null
) {
  const ratio = window.devicePixelRatio || 1;
  canvas.width = Math.round(layout.width * ratio);
  canvas.height = Math.round(layout.height * ratio);
  const context = canvas.getContext("2d");
  if (!context) return;

  let source: CanvasImageSource = image;
  if (patch) {
    const copy = document.createElement("canvas");
    copy.width = image.naturalWidth;
    copy.height = image.naturalHeight;
    const draft = copy.getContext("2d");
    if (draft) {
      const [x, y, w, h] = patch.from;
      draft.drawImage(image, 0, 0);
      draft.drawImage(image, x, y, w, h, patch.to[0], patch.to[1], w, h);
      source = copy;
    }
  }

  context.imageSmoothingQuality = "high";
  const down = edges(layout.rows, layout.scale * ratio);
  layout.rows.forEach((row, y) => {
    const across = edges(row.columns, layout.scale * ratio);
    row.columns.forEach((column, x) => {
      const w = across[x + 1] - across[x];
      const h = down[y + 1] - down[y];
      if (w <= 0 || h <= 0) return;
      context.setTransform(
        column.flip ? -1 : 1,
        0,
        0,
        row.flip ? -1 : 1,
        across[x] + (column.flip ? w : 0),
        down[y] + (row.flip ? h : 0)
      );
      context.drawImage(
        source,
        column.from,
        row.from,
        column.length,
        row.length,
        0,
        0,
        w,
        h
      );
    });
  });
  fillGrain(context, source, spec, layout, ratio);
  const { frame } = spec;
  if (!frame || !border) return;
  const unit = layout.scale * ratio;
  const margin = frame.margin * unit;
  drawFrame(
    context,
    border,
    frame,
    {
      left: margin,
      top: margin,
      width: canvas.width - margin * 2,
      height: canvas.height - margin * 2,
    },
    frame.thickness * unit
  );
}

export function drawFrame(
  context: CanvasRenderingContext2D,
  image: CanvasImageSource,
  frame: Frame,
  area: Area,
  thickness: number
) {
  const [x0, y0, x1, y1] = frame.from;
  const s = frame.width;
  const t = Math.round(thickness);
  const left = Math.round(area.left);
  const top = Math.round(area.top);
  const right = Math.round(area.left + area.width);
  const bottom = Math.round(area.top + area.height);
  const corner = (sx: number, sy: number, dx: number, dy: number) =>
    context.drawImage(image, sx, sy, s, s, dx, dy, t, t);
  const run = (
    sx: number,
    sy: number,
    horizontal: boolean,
    from: number,
    to: number,
    at: number
  ) => {
    const source = (horizontal ? x1 - x0 : y1 - y0) - s * 2;
    const length = to - from;
    if (length <= 0) return;
    const count = Math.max(1, Math.round(length / ((source * t) / s)));
    for (let index = 0; index < count; index += 1) {
      const a = from + Math.round((length * index) / count);
      const b = from + Math.round((length * (index + 1)) / count);
      context.save();
      context.translate(horizontal ? a : at, horizontal ? at : a);
      if (index % 2 === 1) {
        context.translate(horizontal ? b - a : 0, horizontal ? 0 : b - a);
        context.scale(horizontal ? -1 : 1, horizontal ? 1 : -1);
      }
      context.drawImage(
        image,
        sx,
        sy,
        horizontal ? source : s,
        horizontal ? s : source,
        0,
        0,
        horizontal ? b - a : t,
        horizontal ? t : b - a
      );
      context.restore();
    }
  };
  context.setTransform(1, 0, 0, 1, 0, 0);
  corner(x0, y0, left, top);
  corner(x1 - s, y0, right - t, top);
  corner(x0, y1 - s, left, bottom - t);
  corner(x1 - s, y1 - s, right - t, bottom - t);
  run(x0 + s, y0, true, left + t, right - t, top);
  run(x0 + s, y1 - s, true, left + t, right - t, bottom - t);
  run(x0, y0 + s, false, top + t, bottom - t, left);
  run(x1 - s, y0 + s, false, top + t, bottom - t, right - t);
}

const PATCH: readonly [number, number] = [20, 30];
const JITTER = 26;

function seeded(seed: number) {
  let state = seed;
  return () => {
    state = (state * 48271) % 2147483647;
    return state / 2147483647;
  };
}

function softMask(width: number, height: number) {
  const mask = document.createElement("canvas");
  mask.width = width;
  mask.height = height;
  const context = mask.getContext("2d");
  if (!context) return mask;
  context.scale(width / 2, height / 2);
  const fade = context.createRadialGradient(1, 1, 0.45, 1, 1, 1.15);
  fade.addColorStop(0, "black");
  fade.addColorStop(1, "transparent");
  context.fillStyle = fade;
  context.fillRect(0, 0, 2, 2);
  return mask;
}

type Pick = (
  y: number,
  random: () => number
) => readonly [number, number, number];

export function quilt(
  context: CanvasRenderingContext2D,
  image: CanvasImageSource,
  area: Area,
  unit: number,
  pick: Pick
) {
  const width = Math.ceil(PATCH[0] * unit);
  const height = Math.ceil(PATCH[1] * unit);
  if (area.width <= 0 || area.height <= 0 || width <= 0) return;
  const patch = document.createElement("canvas");
  patch.width = width;
  patch.height = height;
  const draft = patch.getContext("2d");
  if (!draft) return;
  const mask = softMask(width, height);
  const random = seeded(7);
  context.save();
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.beginPath();
  context.rect(area.left, area.top, area.width, area.height);
  context.clip();
  const stepX = width / 2;
  const stepY = height / 2;
  for (let y = area.top - stepY; y < area.top + area.height; y += stepY) {
    for (let x = area.left - stepX; x < area.left + area.width; x += stepX) {
      const [sx, sy, sw] = pick(y + stepY, random);
      const flipX = random() < 0.5;
      const flipY = random() < 0.5;
      draft.globalCompositeOperation = "source-over";
      draft.setTransform(
        flipX ? -1 : 1,
        0,
        0,
        flipY ? -1 : 1,
        flipX ? width : 0,
        flipY ? height : 0
      );
      draft.clearRect(0, 0, width, height);
      draft.drawImage(image, sx, sy, sw, PATCH[1], 0, 0, width, height);
      draft.setTransform(1, 0, 0, 1, 0, 0);
      draft.globalCompositeOperation = "destination-in";
      draft.drawImage(mask, 0, 0);
      context.drawImage(patch, x, y);
    }
  }
  context.restore();
}

function fillGrain(
  context: CanvasRenderingContext2D,
  image: CanvasImageSource,
  spec: SheetSpec,
  layout: Layout,
  ratio: number
) {
  const { grain, ys, crop } = spec;
  if (!grain) return;
  const unit = layout.scale * ratio;
  const half = layout.extraX / 2;
  const extraY = Math.max(0, layout.extraY);
  const atX = (x: number) => (x - crop[3]) * unit;
  const atY = (y: number) => (y - crop[0]) * unit;
  const artY = (y: number) => {
    const at = y / unit + crop[0];
    return at < ys[0] ? at : Math.max(ys[0], at - extraY);
  };
  const [top, bottom] = grain.rows;

  const [x, y, w, h] = grain.sample;
  const clean = (random: () => number) =>
    [
      x + random() * (w - PATCH[0]),
      y + random() * (h - PATCH[1]),
      PATCH[0],
    ] as const;

  if (half > 1) {
    grain.columns.forEach((column, side) => {
      const from = side ? atX(grain.seams[1] + half) : atX(grain.frame[0]);
      const to = side
        ? atX(grain.frame[1] + layout.extraX)
        : atX(grain.seams[0] + half);
      quilt(
        context,
        image,
        {
          left: from,
          top: atY(top),
          width: to - from,
          height: atY(bottom + extraY) - atY(top),
        },
        unit,
        (y, random) => {
          const jitter = (random() - 0.5) * 2 * JITTER;
          const at = artY(y);
          if (at + PATCH[1] / 2 > grain.iconsTop) return clean(random);
          const source = Math.min(
            bottom - PATCH[1],
            Math.max(top, at + jitter)
          );
          return [column + random() * 2, source, PATCH[0]];
        }
      );
    });
  }

  if (extraY > 1) {
    const [above, below] = [2, -1];
    quilt(
      context,
      image,
      {
        left: atX(grain.frame[0]),
        top: atY(ys[0] - above),
        width: atX(grain.frame[1] + layout.extraX) - atX(grain.frame[0]),
        height: atY(ys[1] + extraY + below) - atY(ys[0] - above),
      },
      unit,
      (_, random) => clean(random)
    );
  }
}

export function useBoxSize() {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });

  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const measure = () => {
      const width = element.clientWidth;
      const height = element.clientHeight;
      setSize((current) =>
        current.width === width && current.height === height
          ? current
          : { width, height }
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return [ref, size] as const;
}

interface SheetProps {
  art: GameArt;
  spec: SheetSpec;
  patch?: Patch;
  className?: string;
  children: (metrics: SheetMetrics) => ReactNode;
}

export function CupSheet({
  art,
  spec,
  patch,
  className,
  children,
}: Readonly<SheetProps>) {
  const [ref, size] = useBoxSize();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const item = art.item(spec.id);
  const [fallbackWidth, fallbackHeight] = spec.size;
  const src = art.src(spec.id);
  const borderSrc = spec.frame ? art.src(spec.frame.id) : undefined;
  const layout =
    size.width && size.height
      ? layoutOf(
          spec,
          item ?? { w: fallbackWidth, h: fallbackHeight },
          size.width,
          size.height
        )
      : null;

  useEffect(() => {
    if (!src || !item || !size.width || !size.height) return;
    let cancelled = false;
    Promise.all([
      loadImage(src),
      borderSrc ? loadImage(borderSrc).catch(() => null) : null,
    ])
      .then(([image, border]) => {
        const canvas = canvasRef.current;
        if (cancelled || !canvas) return;
        paint(
          canvas,
          image,
          spec,
          layoutOf(spec, item, size.width, size.height),
          patch,
          border
        );
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [src, borderSrc, item, spec, patch, size.width, size.height]);

  return (
    <div
      ref={ref}
      className={cn("cup-sheet", { "cup-sheet--bare": !item }, className)}
    >
      <canvas ref={canvasRef} aria-hidden="true" />
      {layout && children(layout)}
    </div>
  );
}

interface StageProps {
  area: Area;
  design: readonly [number, number];
  className?: string;
  children: ReactNode;
}

export function CupStage({
  area,
  design,
  className,
  children,
}: Readonly<StageProps>) {
  const k = Math.min(area.width / design[0], area.height / design[1]);
  if (k <= 0) return null;
  return (
    <div
      className={cn("cup-stage", className)}
      style={{
        left: area.left,
        top: area.top,
        width: area.width / k,
        height: area.height / k,
        transform: `scale(${k})`,
      }}
    >
      {children}
    </div>
  );
}

interface CardProps {
  art: GameArt;
  sheet: keyof typeof CUPHEAD_SHEETS;
  design: readonly [number, number];
  patch?: Patch;
  className?: string;
  children: ReactNode;
}

export function CupCard({
  art,
  sheet,
  design,
  patch,
  className,
  children,
}: Readonly<CardProps>) {
  return (
    <CupSheet art={art} spec={CUPHEAD_SHEETS[sheet]} patch={patch}>
      {(metrics) => (
        <CupStage area={metrics.area} design={design} className={className}>
          {children}
        </CupStage>
      )}
    </CupSheet>
  );
}

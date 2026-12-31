type Curve = number[][];

const ramp = (a: number, b: number): Curve => [
  [a, 0, 0, 0, (b - a) / 3, 1 / 3],
  [b, 1, (b - a) / 3, 1 / 3, 0, 0],
];

interface Run {
  art: Curve;
  poem: Curve;
  ring?: Curve;
  draft?: Curve;
}

const RUN: Record<"scroll" | "sheet", Run> = {
  scroll: {
    art: ramp(0, 0.6),
    poem: ramp(0.2, 0.7),
    ring: [
      [0.7, 0, 0.0688, 0.2179, 0.0688, 0.2179],
      [1, 1, 0.1331, 0.0029, 0.1331, 0.0029],
    ],
    draft: [
      [0, 0, 0.0481, 0.3968, 0.0481, 0.3968],
      [0.4, 0.8, 0.1472, 0.2595, 0.1472, 0.2595],
    ],
  },
  sheet: {
    art: [[0, 1]],
    poem: [
      [0.3, 0, 0.0379, 0.1055, 0.0379, 0.1055],
      [0.7167, 0.375, 0.0702, 0.1301, 0.0582, 0.1171],
      [1, 1, 0.0274, 0.0564, 0.0274, 0.0564],
    ],
  },
};

const cubic = (curve: Curve, t: number) => {
  if (t <= curve[0][0]) return curve[0][1];
  for (let i = 1; i < curve.length; i++) {
    const [a, p, , , lx, ly] = curve[i - 1];
    const [b, q, rx, ry] = curve[i];
    if (t > b) continue;
    const d = b - a;
    const bezier = (s: number, w: number, x: number, y: number, z: number) =>
      w * (1 - s) ** 3 +
      3 * x * s * (1 - s) ** 2 +
      3 * y * s * s * (1 - s) +
      z * s ** 3;
    let lo = 0;
    let hi = 1;
    for (let n = 0; n < 24; n++) {
      const s = (lo + hi) / 2;
      if (bezier(s, 0, lx, d - rx, d) < t - a) lo = s;
      else hi = s;
    }
    return bezier(lo, p, p + ly, q - ry, q);
  }
  return curve.at(-1)![1];
};

const lookup = (p: number, range: number, curve: (s: number) => number) => {
  const edge = p - range + p * (1 + range / 2 - (p - range));
  return Array.from({ length: 256 }, (_, i) => {
    if (p <= 0) return 0;
    if (p >= 1) return 255;
    const t = Math.min(
      1,
      Math.max(0, (i / 255 - (edge - range)) / (2 * range))
    );
    return 255 * Math.min(1, curve(1 - t * t * (3 - 2 * t)));
  });
};

const load = async (src: string) => {
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = src;
  await image.decode();
  return image;
};

const context = (width: number, height: number) => {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  return canvas.getContext("2d", { willReadFrequently: width < 400 })!;
};

export interface PageSources {
  art: string;
  order: string;
  brush: string | null;
  paper: string | null;
  bare: string | null;
  rise: string | null;
  ring: string | null;
  ringBox: [number, number, number, number];
  sheet: boolean;
  width: number;
  height: number;
}

export interface PagePainter {
  canvas: HTMLCanvasElement;
  progress: number;
  paint: (t: number) => void;
}

export const PAGE_OVERSAMPLE = 1.6;

const TILE_W = 112;
const TILE_H = 180;
const BRUSH_SCALE = 2;
const EVEN_BRUSH = 0.5;

const brushed = (ink: number, bristle: number) => {
  const mixed =
    ink < 0.5 ? 2 * ink * bristle : 1 - 2 * (1 - ink) * (1 - bristle);
  return 255 * Math.min(1, (3 * mixed) ** 2);
};

const LAST_ORDER = 254;
const INK_TO_PAPER = 0.85;
const INK_GAP = 2;
const REACH_FOR_WHOLE_RUN = 120;
const MAX_TAIL = 0.3;

const orderLastStrokes = (masks: Uint8ClampedArray, art: HTMLImageElement) => {
  const small = context(TILE_W, TILE_H);
  small.imageSmoothingQuality = "high";
  small.drawImage(art, 0, 0, TILE_W, TILE_H);
  const picture = small.getImageData(0, 0, TILE_W, TILE_H).data;
  const at = (n: number) =>
    (Math.floor(n / TILE_W) * TILE_W * 3 + (n % TILE_W)) * 4;
  const blank: number[] = [];
  for (let n = 0; n < TILE_W * TILE_H; n++) {
    if (masks[at(n)] >= LAST_ORDER) blank.push(picture[n * 4 + 1]);
  }
  if (!blank.length) return;
  const paper = blank.sort((a, b) => a - b)[blank.length >> 1];
  const inked = (n: number) => picture[n * 4 + 1] < paper * INK_TO_PAPER;
  const steps = new Int16Array(TILE_W * TILE_H).fill(-1);
  const gaps = new Uint8Array(TILE_W * TILE_H);
  const queue: number[] = [];
  for (let n = 0; n < steps.length; n++) {
    if (masks[at(n)] >= LAST_ORDER || !inked(n)) continue;
    steps[n] = 0;
    queue.push(n);
  }
  let reach = 0;
  for (const n of queue) {
    const x = n % TILE_W;
    for (let dy = -TILE_W; dy <= TILE_W; dy += TILE_W) {
      for (let dx = -1; dx <= 1; dx++) {
        const next = n + dy + dx;
        if (x + dx < 0 || x + dx >= TILE_W) continue;
        if (next < 0 || next >= steps.length || steps[next] >= 0) continue;
        if (masks[at(next)] < LAST_ORDER) continue;
        const gap = inked(next) ? 0 : gaps[n] + 1;
        if (gap > INK_GAP) continue;
        gaps[next] = gap;
        steps[next] = steps[n] + 1;
        if (!gap) reach = Math.max(reach, steps[next]);
        queue.push(next);
      }
    }
  }
  if (!reach) return;
  const tail = Math.min(MAX_TAIL, reach / REACH_FOR_WHOLE_RUN);
  for (let n = 0; n < steps.length; n++) {
    const value = masks[at(n)];
    if (value < LAST_ORDER) masks[at(n)] = value * (1 - tail);
    else if (steps[n] >= 0) {
      const along = Math.min(1, steps[n] / reach);
      masks[at(n)] = 255 * (1 - tail + tail * along);
    }
  }
};

export async function createPagePainter(
  sources: PageSources
): Promise<PagePainter> {
  const [art, order, brush, bare, rise, ring, paper] = await Promise.all(
    [
      sources.art,
      sources.order,
      sources.brush,
      sources.bare,
      sources.rise,
      sources.ring,
      sources.paper,
    ].map((src) => (src ? load(src) : Promise.resolve(null)))
  );
  const curves = RUN[sources.sheet ? "sheet" : "scroll"];
  const tiles = context(TILE_W * 3, TILE_H);
  tiles.drawImage(order!, 0, 0);
  const masks = tiles.getImageData(0, 0, TILE_W * 3, TILE_H).data;
  if (!sources.sheet) orderLastStrokes(masks, art!);
  let lift: Uint8ClampedArray | null = null;
  if (rise) {
    tiles.drawImage(rise, 0, 0);
    lift = tiles.getImageData(0, 0, TILE_W * 3, TILE_H).data;
  }
  const density = Math.max(1, window.devicePixelRatio / PAGE_OVERSAMPLE);
  const page = context(
    Math.round(sources.width * density),
    Math.round(sources.height * density)
  );
  const ringLayer = context(page.canvas.width, page.canvas.height);
  const scale = brush ? BRUSH_SCALE : 1;
  const inkW = TILE_W * scale;
  const inkH = TILE_H * scale;
  const inkLayer = context(inkW, inkH);
  let bristles: Uint8ClampedArray | null = null;
  if (brush) {
    inkLayer.drawImage(brush, 0, 0, inkW, inkH);
    bristles = inkLayer.getImageData(0, 0, inkW, inkH).data;
  }
  const ringMask = context(TILE_W, TILE_H);
  const liftLayer = context(TILE_W, TILE_H);
  const ink = inkLayer.createImageData(inkW, inkH);
  const circle = ringMask.createImageData(TILE_W, TILE_H);
  const lifted = liftLayer.createImageData(TILE_W, TILE_H);
  const { width: X, height: Y } = page.canvas;
  const [rx, ry, rw, rh] = sources.ringBox.map((part) => part * density);

  let picture: CanvasImageSource = art!;
  if (paper) {
    const flat = context(art!.naturalWidth, art!.naturalHeight);
    flat.drawImage(paper, 0, 0, flat.canvas.width, flat.canvas.height);
    flat.globalCompositeOperation = "multiply";
    flat.drawImage(art!, 0, 0);
    picture = flat.canvas;
  }

  const masked = (
    target: CanvasRenderingContext2D,
    mask: HTMLCanvasElement,
    x: number,
    y: number,
    w: number,
    h: number,
    source: CanvasImageSource
  ) => {
    target.globalCompositeOperation = "copy";
    target.imageSmoothingQuality = "high";
    target.drawImage(mask, 0, 0, X, Y);
    target.globalCompositeOperation = "source-in";
    target.drawImage(source, x, y, w, h);
  };

  const fillInk = (forArt: number[], forPoem: number[], draft: number) => {
    for (let y = 0, i = 3; y < inkH; y++) {
      const row = Math.floor(y / scale) * TILE_W * 3;
      for (let x = 0; x < inkW; x++, i += 4) {
        const j = (row + Math.floor(x / scale)) * 4;
        const poem = masks[j + TILE_W * 4] / 255;
        const value = masks[j];
        const bristle = bristles ? (bristles[i - 3] / 255) ** 2 : EVEN_BRUSH;
        const drawn = brushed(forArt[value] / 255, bristle);
        ink.data[i] =
          Math.max(drawn, draft) * (1 - poem) + forPoem[value] * poem;
      }
    }
  };

  const painter: PagePainter = {
    canvas: page.canvas,
    progress: 1,
    paint(t) {
      this.progress = t;
      const artAt = cubic(curves.art, t);
      const draft = curves.draft ? cubic(curves.draft, t) * 61 : 0;
      const forArt = lookup(artAt, 0.08, (s) => s * s);
      const forPoem = lookup(
        cubic(curves.poem, t),
        sources.sheet ? 0.01 : 0.02,
        (s) => s
      );
      const forRing = curves.ring
        ? lookup(cubic(curves.ring, t), 0.08, (s) => 5 * s ** 3)
        : forPoem;
      fillInk(forArt, forPoem, draft);
      for (let i = 0; i < TILE_W * TILE_H; i++) {
        const j = Math.floor(i / TILE_W) * TILE_W * 3 + (i % TILE_W);
        circle.data[i * 4 + 3] = forRing[masks[(j + TILE_W * 2) * 4]];
      }
      inkLayer.putImageData(ink, 0, 0);
      ringMask.putImageData(circle, 0, 0);
      masked(page, inkLayer.canvas, 0, 0, X, Y, picture);
      if (bare) {
        page.globalCompositeOperation = "destination-over";
        page.drawImage(bare, 0, 0, X, Y);
      }
      if (ring) {
        masked(ringLayer, ringMask.canvas, rx, ry, rw, rh, ring);
        page.globalCompositeOperation = "source-over";
        page.globalAlpha = 0.92;
        page.drawImage(ringLayer.canvas, 0, 0);
        page.globalAlpha = 1;
      }
      if (lift && t < 0.5) {
        for (let y = 0, i = 3; y < TILE_H; y++) {
          for (let x = 0; x < TILE_W; x++, i += 4) {
            const j = (y * TILE_W * 3 + x) * 4;
            const from = lift[j];
            const to = lift[j + TILE_W * 4];
            lifted.data[i] = (255 * (t * 510 - from)) / Math.max(1, to - from);
          }
        }
        liftLayer.putImageData(lifted, 0, 0);
        page.globalCompositeOperation = "destination-in";
        page.drawImage(liftLayer.canvas, 0, 0, X, Y);
      }
    },
  };
  return painter;
}

const FLAT_SAMPLES = 4;

export function tiltedPainter(
  painter: PagePainter,
  [a, b, c, d, e, f, g, i]: number[],
  scale: number,
  width: number,
  height: number
): PagePainter {
  const density = Math.max(1, window.devicePixelRatio);
  const target = context(
    Math.round(width * density),
    Math.round(height * density)
  );
  const { width: W, height: H } = target.canvas;
  const { width: X, height: Y } = painter.canvas;
  const source = painter.canvas.getContext("2d")!;
  const tilted = target.createImageData(W, H);
  const places = new Int32Array(W * H);
  const samples = new Int32Array(W * H * FLAT_SAMPLES);
  const outside = X * Y * 4;
  let count = 0;
  for (let n = 0; n < W * H; n++) {
    let hits = 0;
    for (let s = 0; s < FLAT_SAMPLES; s++) {
      const px = ((n % W) + 0.25 + (s % 2) / 2) / density / scale;
      const py =
        (Math.floor(n / W) + 0.25 + Math.floor(s / 2) / 2) / density / scale;
      const ux = a - g * px;
      const uy = d - g * py;
      const vx = b - i * px;
      const vy = e - i * py;
      const area = ux * vy - vx * uy;
      const u = Math.floor((X * ((px - c) * vy - vx * (py - f))) / area);
      const v = Math.floor((Y * (ux * (py - f) - (px - c) * uy)) / area);
      const hit = u >= 0 && u < X && v >= 0 && v < Y;
      samples[count * FLAT_SAMPLES + s] = hit ? (v * X + u) * 4 : outside;
      if (hit) hits++;
    }
    if (hits) places[count++] = n;
  }
  const from = new Uint8Array(outside + 4);
  const output = tilted.data;
  return {
    canvas: target.canvas,
    progress: painter.progress,
    paint(t) {
      this.progress = t;
      painter.paint(t);
      from.set(source.getImageData(0, 0, X, Y).data);
      for (let n = 0, s = 0; n < count; n++) {
        const to = places[n] * 4;
        let red = 0;
        let green = 0;
        let blue = 0;
        let alpha = 0;
        for (const end = s + FLAT_SAMPLES; s < end; s++) {
          const spot = samples[s];
          const weight = from[spot + 3];
          red += from[spot] * weight;
          green += from[spot + 1] * weight;
          blue += from[spot + 2] * weight;
          alpha += weight;
        }
        const part = alpha || 1;
        output[to] = red / part;
        output[to + 1] = green / part;
        output[to + 2] = blue / part;
        output[to + 3] = alpha / FLAT_SAMPLES;
      }
      target.putImageData(tilted, 0, 0);
    },
  };
}

const MAX_FRAME_MS = 50;

export const runAnimation = (
  alive: () => boolean,
  ms: number,
  frame: (t: number) => void
) =>
  new Promise<void>((end, fail) => {
    let t = 0;
    let last = performance.now();
    const step = (now: number) => {
      if (!alive()) return end();
      t = Math.min(1, t + Math.min(MAX_FRAME_MS, Math.max(0, now - last)) / ms);
      last = now;
      try {
        frame(t);
      } catch (error) {
        return fail(error);
      }
      if (t < 1) requestAnimationFrame(step);
      else end();
    };
    step(last);
  });

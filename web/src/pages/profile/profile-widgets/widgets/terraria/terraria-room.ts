import { BLOCKS, OBJECTS, WALLS } from "./terraria-atlas";

const M = 3;
const FLAME_STAGGER_MS = 170;
const DUST_CYCLE_MS = 5200;
const GOLD_CYCLE_MS = 1500;

type Lamp = [number, number, number, number, number, number?];
type Light = [number, number, Lamp];
type Cells = Record<string, string>;

export interface RoomImages {
  blocks: HTMLImageElement;
  walls: HTMLImageElement;
  furniture: HTMLImageElement;
}

export interface RoomCanvases {
  room: HTMLCanvasElement;
  light: HTMLCanvasElement;
  glow: HTMLCanvasElement;
  ore?: HTMLCanvasElement | null;
  day?: HTMLCanvasElement | null;
}

export interface RoomEffect {
  kind: "flame" | "dust" | "gold" | "fire";
  x: number;
  y: number;
  scale: number;
  delay: number;
}

const rnd = (x: number, y: number, k = 0) => {
  let h = (x + 37) * 374761393 + (y + 91) * 668265263 + k * 974634;
  h = (h ^ (h >>> 13)) * 1274126177;
  return (((h ^ (h >>> 16)) >>> 0) % 1000) / 1000;
};

const frame = (
  u: unknown,
  d: unknown,
  l: unknown,
  r: unknown,
  v: number
): number[] => {
  if (u && d && l && r) return [1 + v, 1];
  if (!u && d && l && r) return [1 + v, 0];
  if (u && !d && l && r) return [1 + v, 2];
  if (!l && u && d && r) return [0, v];
  if (!r && u && d && l) return [4, v];
  if (!u && !l && d && r) return [2 * v, 3];
  if (!u && !r && d && l) return [1 + 2 * v, 3];
  if (!d && !l && u && r) return [2 * v, 4];
  if (!d && !r && u && l) return [1 + 2 * v, 4];
  if (l && r) return [6 + v, 4];
  if (u && d) return [5, v];
  if (d) return [6 + v, 0];
  if (u) return [6 + v, 3];
  if (r) return [9, v];
  return l ? [12, v] : [9 + v, 3];
};

const MERGE: Record<string, number[]> = {
  "2111": [8, 6, 1],
  "1211": [8, 5, 1],
  "1121": [9, 7],
  "1112": [8, 7],
  "2121": [2, 5, 2],
  "2112": [3, 5, 2],
  "1221": [2, 6, 2],
  "1212": [3, 6, 2],
  "1122": [10, 7],
  "2211": [8, 10, 1],
  "2122": [11, 5],
  "1222": [11, 8],
  "2212": [12, 8],
  "2221": [12, 5],
  "2222": [6, 11, 1],
  "0211": [13, 0, 1],
  "2011": [13, 1, 1],
  "1102": [13, 2, 1],
  "1120": [13, 3, 1],
  "1201": [4, 5],
  "1210": [5, 5],
  "2101": [4, 8],
  "2110": [5, 8],
  "0200": [6, 5],
  "2000": [6, 8],
  "1200": [7, 5],
  "2100": [7, 8],
  "0121": [0, 11, 1],
  "0112": [3, 11, 1],
  "1021": [0, 12, 1],
  "1012": [3, 12, 1],
  "0022": [9, 11, 1],
  "0020": [0, 13, 1],
  "0002": [3, 13, 1],
  "0021": [0, 14, 1],
  "0012": [3, 14, 1],
  "2200": [6, 12],
};

const merge = (sides: number[], corners: number[], v: number) => {
  const q = [...sides];
  const [a, b, c, e] = corners;
  if (q.every((k) => k === 1)) {
    const at = (x: number, y: number) => [x, y + 2 * v];
    if (a === 2) return at(1, 6);
    if (b === 2) return at(0, 6);
    if (c === 2) return at(1, 5);
    return e === 2 ? at(0, 5) : [1 + v, 1];
  }
  const get = () => MERGE[q.join("")];
  for (const k of [2, 3, 0, 1]) {
    if (get()) break;
    if (q[k] === 2 && q.filter((z) => z === 2).length > 1) q[k] = 1;
  }
  const f = get();
  if (!f) return null;
  return f[2] === 1 ? [f[0] + v, f[1]] : [f[0], f[1] + v * (f[2] || 1)];
};

const LAMPS: Record<string, Lamp> = {
  torch: [1.3, 1.08, 0.74, 9, 6],
  lantern: [1.25, 0.92, 0.66, 8, 24],
  brass: [1.25, 1.05, 0.72, 8, 20],
  caged: [1.1, 0.9, 0.6, 8, 22],
  chand: [1.35, 1.12, 0.78, 24, 26],
  chand3: [1.35, 1.12, 0.78, 24, 26],
  candle: [0.95, 0.78, 0.5, 8, 4],
  candelabra: [1.2, 1, 0.68, 16, 6],
  tiki: [1.3, 1.05, 0.7, 8, 6],
  post: [1.25, 1.15, 0.95, 8, 16],
  fire0: [1.4, 1.02, 0.6, 24, 14],
  fly: [0.62, 1, 0.72, 8, 22],
  orb: [0.4, 0.55, 1, 16, 12],
  furnace: [1, 0.66, 0.36, 24, 22],
  alch: [0.55, 0.85, 0.75, 24, 24],
};

const THIN = new Set([
  "plat",
  "web",
  "beam",
  "vine",
  "cop",
  "sil",
  "gol",
  "pla",
]);

interface RoomOptions {
  sc?: number;
  ox?: number;
  oy?: number;
  amb?: number[];
  sky?: number[] | null;
}

class Room {
  n: number;
  h: number;
  w: number;
  t: number;
  sc = 2;
  ox = 0;
  oy = 0;
  amb = [0.2, 0.19, 0.27];
  sky: number[] | null = null;
  walls: Cells = {};
  blocks: Cells = {};
  objects: [string, number, number][] = [];
  lights: Light[] = [];
  flames: [number, number][] = [];
  frames: Record<string, number[]> = {};

  constructor(n: number, h: number, options: RoomOptions) {
    this.n = n;
    this.h = h;
    Object.assign(this, options);
    this.w = n + 2 * M;
    this.t = h + 2 * M;
  }

  each(
    x0: number,
    y0: number,
    x1: number,
    y1: number,
    run: (cell: string, x: number, y: number) => void
  ) {
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) run(`${x},${y}`, x, y);
    }
    return this;
  }

  wall(k: string, x0 = -M, y0 = -M, x1 = this.n + M - 1, y1 = this.h + M - 1) {
    return this.each(x0, y0, x1, y1, (c) => {
      this.walls[c] = k;
    });
  }

  blk(k: string | null, x0: number, y0: number, x1 = x0, y1 = y0) {
    return this.each(x0, y0, x1, y1, (c) => {
      if (k) this.blocks[c] = k;
      else delete this.blocks[c];
    });
  }

  row(k: string, y: number, y1 = y) {
    return this.blk(k, -M, y, this.n + M - 1, y1);
  }

  put(name: string, x: number, y: number, dx = 0) {
    const top = y * 16 - OBJECTS[name][3] + 2;
    this.objects.push([name, x * 16 + dx, top]);
    return this.lamp(name, x * 16 + dx, top);
  }

  hang(name: string, x: number, y: number, dx = 0) {
    this.objects.push([name, x * 16 + dx, y * 16]);
    return this.lamp(name, x * 16 + dx, y * 16);
  }

  torch(x: number, y: number) {
    this.objects.push(["torch", x * 16 - 2, y * 16 - 2]);
    this.flames.push([x * 16 - 3, y * 16 - 2]);
    return this.lamp("torch", x * 16 - 2, y * 16);
  }

  lamp(name: string, px: number, py: number) {
    const l = LAMPS[name];
    if (l) this.lights.push([(px + l[3]) / 16, (py + l[4]) / 16, l]);
    return this;
  }

  fill(x: number, y: number, v = 0.95) {
    this.lights.push([x, y, [v, v * 0.94, v * 0.84, 0, 0, 1]]);
    return this;
  }

  isOre(key: string) {
    return /^o\d/.test(this.blocks[key] ?? "");
  }

  solid(cell: string) {
    const b = this.blocks[cell];
    return Boolean(b) && !THIN.has(b);
  }

  private tiles(
    g: CanvasRenderingContext2D,
    image: HTMLImageElement,
    cells: Cells,
    kind: "walls" | "blocks"
  ) {
    const isWall = kind === "walls";
    const names = isWall ? WALLS : BLOCKS;
    const [cols, step, size, off, bw, bh] = isWall
      ? [3, 36, 32, 8, 468, 180]
      : [4, 18, 16, 0, 288, 270];
    const group = (k?: string) =>
      k && (k === "stone" || k === "ash" || /^o\d/.test(k)) ? "S" : k;
    const same = (k: string, x: number, y: number) =>
      group(cells[`${x},${y}`]) === group(k);
    const outside = (x: number, y: number) =>
      x < -M || x >= this.n + M || y >= this.h + M || y < -M;

    this.each(-M, -M, this.n + M - 1, this.h + M - 1, (cell, x, y) => {
      const k = cells[cell];
      if (!k) return;
      const i = names.indexOf(k);
      const mix = !isWall && (k === "stone" || /^o\d/.test(k));
      const near = (nx: number, ny: number) => {
        if (outside(nx, ny)) return 1;
        const other = cells[`${nx},${ny}`];
        if (!other || !this.solid(`${nx},${ny}`)) return 0;
        if (other === k) return 1;
        if (k === "stone") {
          return other === "dirt" || /^o\d/.test(other) ? 2 : 1;
        }
        return 2;
      };
      const v = Math.floor(rnd(x, y, i) * 3);
      const sides = mix
        ? [near(x, y - 1), near(x, y + 1), near(x - 1, y), near(x + 1, y)]
        : [];
      const blends = sides.includes(2) || (mix && sides.every(Boolean));
      let f: number[];
      if (k === "plat") f = [0, 0];
      else if (!isWall && k === "dirt") f = [1 + v, 1];
      else if (mix) {
        const corners = [
          near(x - 1, y - 1),
          near(x + 1, y - 1),
          near(x - 1, y + 1),
          near(x + 1, y + 1),
        ];
        f =
          (blends ? merge(sides, corners, v) : null) ??
          frame(sides[0], sides[1], sides[2], sides[3], v);
        this.frames[cell] = f;
      } else {
        f = frame(
          same(k, x, y - 1) ||
            outside(x, y - 1) ||
            (k === "vine" && this.solid(`${x},${y - 1}`)),
          same(k, x, y + 1) || outside(x, y + 1),
          same(k, x - 1, y) || outside(x - 1, y),
          same(k, x + 1, y) || outside(x + 1, y),
          v
        );
      }
      g.drawImage(
        image,
        (i % cols) * bw + f[0] * step,
        Math.floor(i / cols) * bh + f[1] * step,
        size,
        size,
        (x + M) * 16 - off,
        (y + M) * 16 - off,
        size,
        size
      );
    });
  }

  private place(canvas: HTMLCanvasElement) {
    canvas.style.left = `${this.ox - M * 16 * this.sc}px`;
    canvas.style.top = `${this.oy - M * 16 * this.sc}px`;
    canvas.style.width = `${this.w * 16 * this.sc}px`;
    canvas.style.height = `${this.t * 16 * this.sc}px`;
  }

  private shade(light: HTMLCanvasElement) {
    const { w, t } = this;
    const count = w * t;
    const channels = [0, 1, 2].map(() => new Float32Array(count));
    const pass = new Float32Array(count);
    this.each(-M, -M, this.n + M - 1, this.h + M - 1, (cell, x, y) => {
      const i = (y + M) * w + x + M;
      pass[i] = this.solid(cell) ? 0.58 : 0.87;
      const open = this.sky && !this.walls[cell] && !this.solid(cell);
      for (let q = 0; q < 3; q++) {
        channels[q][i] = open && this.sky ? this.sky[q] : 0;
      }
    });
    for (const [x, y, l] of this.lights) {
      const cx = x + M - 0.5;
      const cy = y + M - 0.5;
      for (let a = 0; a < 2; a++) {
        for (let b = 0; b < 2; b++) {
          const px = Math.floor(cx) + a;
          const py = Math.floor(cy) + b;
          if (px < 0 || py < 0 || px >= w || py >= t) continue;
          const f = 1 - 0.16 * (Math.abs(cx - px) + Math.abs(cy - py));
          for (let q = 0; q < 3; q++) {
            const i = py * w + px;
            channels[q][i] = Math.max(
              channels[q][i],
              [l[0], l[1], l[2]][q] * f
            );
          }
        }
      }
    }
    const spread = (a: Float32Array, i: number, from: number) => {
      const v = a[from] * pass[i];
      if (v > a[i]) a[i] = v;
    };
    for (const a of channels) {
      for (let p = 0; p < 4; p++) {
        for (let y = 0; y < t; y++) {
          for (let x = 1; x < w; x++) spread(a, y * w + x, y * w + x - 1);
          for (let x = w - 2; x >= 0; x--) spread(a, y * w + x, y * w + x + 1);
        }
        for (let x = 0; x < w; x++) {
          for (let y = 1; y < t; y++) spread(a, y * w + x, (y - 1) * w + x);
          for (let y = t - 2; y >= 0; y--)
            spread(a, y * w + x, (y + 1) * w + x);
        }
      }
    }
    const small = document.createElement("canvas");
    small.width = w;
    small.height = t;
    const sg = small.getContext("2d");
    const lg = light.getContext("2d");
    if (!sg || !lg) return;
    const image = sg.createImageData(w, t);
    for (let i = 0; i < count; i++) {
      for (let q = 0; q < 3; q++) {
        let v = 0;
        let k = 0;
        const x = i % w;
        const y = Math.floor(i / w);
        for (let a = -1; a < 2; a++) {
          for (let b = -1; b < 2; b++) {
            const px = x + a;
            const py = y + b;
            if (px < 0 || py < 0 || px >= w || py >= t) continue;
            const f = (a ? 1 : 2) * (b ? 1 : 2);
            v += channels[q][py * w + px] * f;
            k += f;
          }
        }
        image.data[i * 4 + q] = 255 * Math.min(1, Math.max(this.amb[q], v / k));
      }
      image.data[i * 4 + 3] = 255;
    }
    sg.putImageData(image, 0, 0);
    light.width = w * 8;
    light.height = t * 8;
    lg.imageSmoothingEnabled = true;
    lg.imageSmoothingQuality = "high";
    lg.drawImage(small, 0, 0, w * 8, t * 8);
    this.place(light);
  }

  draw(images: RoomImages, canvases: RoomCanvases): RoomEffect[] {
    const { w, t, sc } = this;
    const { room, glow, ore } = canvases;
    room.width = w * 16;
    room.height = t * 16;
    const g = room.getContext("2d");
    if (!g) return [];
    this.frames = {};
    this.tiles(g, images.walls, this.walls, "walls");
    const beams: Cells = {};
    const rest: Cells = {};
    for (const [cell, k] of Object.entries(this.blocks)) {
      (k === "beam" ? beams : rest)[cell] = k;
    }
    this.tiles(g, images.blocks, beams, "blocks");
    for (const [name, x, y] of this.objects) {
      const r = OBJECTS[name];
      if (name === "fire0") continue;
      g.drawImage(
        images.furniture,
        r[0],
        r[1],
        r[2],
        r[3],
        x + M * 16,
        y + M * 16,
        r[2],
        r[3]
      );
    }
    this.tiles(g, images.blocks, rest, "blocks");
    this.place(room);
    this.shade(canvases.light);

    glow.width = w * 4;
    glow.height = t * 4;
    const gg = glow.getContext("2d");
    for (const [x, y, l] of this.lights) {
      if (l[5] || !gg) continue;
      const cx = (x + M) * 4;
      const cy = (y + M) * 4;
      const q = gg.createRadialGradient(cx, cy, 0, cx, cy, 14);
      const c = [l[0], l[1], l[2]].map((v) =>
        Math.min(255, Math.floor(v * 200))
      );
      q.addColorStop(0, `rgba(${c},.42)`);
      q.addColorStop(0.2, `rgba(${c},.13)`);
      q.addColorStop(1, `rgba(${c},0)`);
      gg.fillStyle = q;
      gg.fillRect(cx - 18, cy - 18, 36, 36);
    }
    this.place(glow);

    const ores = Object.keys(this.blocks)
      .filter((key) => this.isOre(key))
      .map((key) => ({
        key,
        x: Number(key.split(",")[0]),
        y: Number(key.split(",")[1]),
      }));
    if (ore) this.highlight(images.blocks, ore, ores);

    const effects: RoomEffect[] = this.flames.map(([x, y], i) => ({
      kind: "flame",
      x: this.ox + x * sc,
      y: this.oy + y * sc,
      scale: sc,
      delay: -i * FLAME_STAGGER_MS,
    }));
    for (const { x, y } of ores) {
      const spot = (kind: "dust" | "gold", a: number, b: number, ms: number) =>
        effects.push({
          kind,
          x: this.ox + Math.round(x * 16 + rnd(x, y, a) * 10) * sc,
          y: this.oy + Math.round(y * 16 + rnd(x, y, b) * 10) * sc,
          scale: sc,
          delay: -Math.round(rnd(x, y, a + 7) * ms),
        });
      spot("dust", 1, 2, DUST_CYCLE_MS);
      spot("gold", 4, 5, GOLD_CYCLE_MS);
    }
    for (const [name, x, y] of this.objects) {
      if (name !== "fire0") continue;
      effects.push({
        kind: "fire",
        x: this.ox + x * sc,
        y: this.oy + y * sc,
        scale: sc,
        delay: 0,
      });
    }
    return effects;
  }

  daylight(light: HTMLCanvasElement) {
    this.sky = [1, 1, 1];
    this.amb = [0.74, 0.72, 0.72];
    this.shade(light);
  }

  private highlight(
    image: HTMLImageElement,
    canvas: HTMLCanvasElement,
    ores: { key: string; x: number; y: number }[]
  ) {
    canvas.width = this.w * 16;
    canvas.height = this.t * 16;
    const q = canvas.getContext("2d");
    if (!q) return;
    for (const { key, x, y } of ores) {
      const i = BLOCKS.indexOf(this.blocks[key]);
      const f = this.frames[key] ?? [1, 1];
      q.drawImage(
        image,
        (i % 4) * 288 + f[0] * 18,
        Math.floor(i / 4) * 270 + f[1] * 18,
        16,
        16,
        (x + M) * 16,
        (y + M) * 16,
        16,
        16
      );
    }
    q.globalCompositeOperation = "multiply";
    q.fillStyle = "rgb(255,225,150)";
    for (const { x, y } of ores) {
      q.fillRect((x + M) * 16, (y + M) * 16, 16, 16);
    }
    this.place(canvas);
  }
}

export const VEINS: Record<string, [number, number][]> = {
  "2x2": [
    [1, 0],
    [5, 0],
    [10, 0],
    [14, 0],
    [1, 9],
    [5, 9],
    [10, 9],
    [14, 9],
  ],
  "4x2": [
    [2, 0],
    [8, 0],
    [14, 0],
    [20, 0],
    [26, 0],
    [31, 0],
    [2, 9],
    [7, 9],
    [12, 9],
    [17, 9],
    [22, 9],
    [27, 9],
    [31, 9],
  ],
};

export const BANNER_WALLS: Record<
  string,
  { n: number; ox: number; bm: number[] }
> = {
  "4x2": { n: 48, ox: 0, bm: [0, 16, 31, 47] },
  "2x2": { n: 24, ox: -4, bm: [0, 23] },
  "1x2": { n: 12, ox: -6, bm: [0, 11] },
};

const ROOMS: Record<string, (arg: string) => Room> = {
  vacant: (a) => {
    const [w, h] = a.split("_").map(Number);
    const n = 2 * Math.round(w / 64);
    const tall = h > 200;
    const f = tall ? 10 : 4;
    const r = new Room(n, f + 1, {
      ox: (w - n * 32) / 2,
      oy: tall ? 0 : 8,
      sc: 2,
      amb: [0.26, 0.25, 0.34],
    })
      .wall("gray")
      .row("gray", -3, tall ? 0 : -1)
      .row("wood", f, f + 3);
    const y = tall ? 1 : 0;
    return r
      .blk("beam", 1, y, 1, f - 1)
      .blk("beam", n - 2, y, n - 2, f - 1)
      .blk("web", 2, y, 3, y)
      .blk("web", 2, y + 1)
      .blk("web", n - 4, y, n - 3, y)
      .blk("web", 0, y)
      .blk("web", n - 1, y)
      .torch(1, tall ? 4 : 1)
      .torch(n - 2, tall ? 4 : 1)
      .put(n > 9 ? "clay" : "bottle", n > 9 ? 2 : 0, f, n > 9 ? 8 : 0);
  },
  portrait: () =>
    new Room(5, 5, { ox: -10, oy: 20, sc: 2 })
      .wall("gray")
      .row("gray", -1)
      .row("wood", 3, 5)
      .blk("beam", 4, 0, 4, 2)
      .hang("lantern", 0, 0)
      .put("barrel", 3, 3, -4)
      .blk("web", 4, 0)
      .fill(2.4, 1.5, 0.9),
  small: () =>
    new Room(8, 5, { ox: 10, oy: 8, sc: 2 })
      .wall("gray")
      .row("gray", -3, -1)
      .row("wood", 4, 7)
      .blk("beam", 4, 0, 4, 3)
      .blk("beam", 8, 0, 8, 3)
      .hang("lantern", 3, 0, 6)
      .put("barrel", 2, 4, 8)
      .blk("web", 7, 0)
      .fill(1.5, 2.2)
      .fill(6, 2, 0.6),
  equipment: (z) => {
    const b = z === "3x2";
    const n = b ? 18 : 12;
    const r = new Room(n, 7, { ox: b ? -2 : -4, oy: 16, sc: 3 })
      .wall("gray")
      .row("gray", -3, -1)
      .row("gray", 6, 9)
      .blk("beam", b ? 4 : 3, 0, b ? 4 : 3, 5)
      .blk("beam", n - 1, 0, n - 1, 5)
      .hang("lantern", b ? 3 : 2, 0, b ? 0 : -4)
      .fill(b ? 1.8 : 0.9, 3.6)
      .fill(n / 2 + 2, 3, 0.75)
      .fill(n - 2, 3, 0.9)
      .blk("web", b ? 3 : 2, 0)
      .blk("web", 0, 0)
      .blk("web", n - 2, 0);
    if (b) {
      return r
        .put("clay", 0, 6, -8)
        .put("knight", 15, 6)
        .put("goldchest", 12, 6)
        .blk("beam", 10, 0, 10, 5)
        .torch(17, 2);
    }
    return r.put("barrel", 9, 6, 6).put("clay2", 7, 6);
  },
  inventory: () =>
    new Room(18, 11, { ox: -4, sc: 2 })
      .wall("plank")
      .row("wood", -3, 0)
      .row("wood", 10, 13)
      .blk("beam", 0, 1, 0, 9)
      .blk("beam", 17, 1, 17, 9)
      .hang("brass", 5, 1)
      .hang("brass", 12, 1)
      .torch(0, 4)
      .torch(17, 4)
      .put("chest", 1, 10)
      .put("chest", 3, 10)
      .put("goldchest", 5, 10)
      .put("barrel", 7, 10, 4)
      .put("crate", 10, 10)
      .put("icrate", 12, 10)
      .put("keg", 14, 10)
      .blk("web", 16, 1)
      .blk("web", 1, 1),
  bosses: (z) => {
    const layout: Record<
      string,
      [number, number, number, number, number, number, number[], number[]]
    > = {
      "4x2": [36, 11, 2, 0, 0, 10, [0, 12, 23, 35], [3, 7]],
      "2x2": [24, 14, 1.5, -4, 16, 13, [0, 11, 12, 23], [3, 7, 11]],
      "2x1": [36, 10, 1, -4, -8, 10, [0, 12, 23, 35], [4, 7]],
    };
    const [n, h, sc, ox, oy, fl, beams, torches] = layout[z];
    let top = -1;
    if (z === "2x1" || z === "2x2") top = 0;
    const r = new Room(n, h, { ox, oy, sc, amb: [0.5, 0.45, 0.46] })
      .wall("red")
      .row("gray", -3, z === "4x2" ? -1 : top)
      .row("wood", fl, fl + 4);
    for (const x of beams) {
      r.blk("beam", x, z === "2x2" ? 0 : 1, x, fl - 1);
      for (const y of torches) r.torch(x, y);
    }
    if (z === "4x2") {
      r.hang("chand3", 5, 1).hang("chand3", 16, 1, 8).hang("chand3", 28, 1);
    }
    return r;
  },
  banners: (z) => {
    const { n, ox, bm } = BANNER_WALLS[z];
    const r = new Room(n, 14, {
      ox,
      oy: -8,
      sc: 1.5,
      amb: [0.66, 0.62, 0.62],
    })
      .wall("gray")
      .row("wood", -3, 1)
      .row("wood", 14, 17);
    for (const y of [2, 6, 10]) r.blk("plat", 0, y, n - 1, y);
    for (const x of bm) {
      r.blk("beam", x, 2, x, 13);
      for (const y of [4, 8, 12]) r.torch(x, y);
    }
    return r;
  },
  graveyard: (z) => {
    const b = z === "4x2";
    const sc = b ? 2 : 3;
    const fl = b ? 9 : 6;
    const n = b ? 36 : 12;
    const r = new Room(n, fl + 2, {
      ox: b ? 0 : -4,
      oy: b ? 0 : 16,
      sc,
      amb: [0.17, 0.19, 0.34],
      sky: [0.52, 0.57, 0.85],
    })
      .row("grass", fl)
      .row("dirt", fl + 1, fl + 4)
      .wall("iron", 0, fl - 1, n - 1, fl - 1);
    if (b) {
      return r
        .put("tree0", -2, fl)
        .put("post", 0, fl)
        .put("post", 22, fl)
        .put("tree2", 29, fl)
        .put("post", 34, fl, 8)
        .put("candle", 4, fl, 6)
        .put("candle", 11, fl)
        .put("candle", 16, fl, 4);
    }
    return r
      .put("post", 0, fl, 6)
      .put("post", 10, fl, 6)
      .put("candle", 4, fl, 2)
      .put("candle", 7, fl, -2);
  },
  dryad: (z) => {
    const b = z === "2x2";
    const n = b ? 12 : 18;
    const fl = b ? 6 : 4;
    const o = 3;
    const r = new Room(n, fl + 2, {
      ox: -4,
      oy: b ? 16 : 8,
      sc: b ? 3 : 2,
      amb: [0.45, 0.44, 0.42],
      sky: [1, 1, 1],
    })
      .wall("living", o, -M, n + M - 1, fl + M + 1)
      .row("leaf", -3, -1)
      .row("lwood", fl, fl + 3);
    r.blk("grass", -M, fl, o - 1, fl)
      .blk("dirt", -M, fl + 1, o - 1, fl + 3)
      .blk("leaf", -M, 0, b ? 1 : 0, 0)
      .blk("leaf", n - 3, 0, n + M - 1, 0)
      .blk("lwood", n - 1, 1, n + M - 1, fl - 1)
      .blk("beam", o, 0, o, fl - 1)
      .blk("vine", 0, b ? 1 : 1, 0, b ? 2 : 1)
      .blk("vine", o + 1, 0, o + 1, b ? 1 : 0)
      .blk("vine", n - 3, 1, n - 3, b ? 2 : 1);
    return r
      .hang("brass", b ? 7 : 11, 0)
      .put("sun", b ? -1 : -2, fl, b ? -2 : 0)
      .put("clay", n - 3, fl);
  },
  town: townRoom,
  savings: (z) => {
    const o = z === "1x1";
    const n = o ? 8 : 18;
    const r = new Room(n, 5, {
      ox: o ? 10 : -4,
      oy: 8,
      sc: 2,
      amb: [0.24, 0.21, 0.22],
    })
      .wall("stone")
      .row("stone", -3, -1)
      .row("stone", 4, 7);
    r.torch(0, 0)
      .torch(o ? 7 : 17, 0)
      .fill(n / 2, 1, 0.8);
    if (o) {
      return r
        .blk("gol", 0, 3, 2, 3)
        .blk("gol", 1, 2)
        .blk("sil", 5, 3, 7, 3)
        .blk("pla", 6, 2);
    }
    return r
      .blk("gol", 0, 3, 3, 3)
      .blk("gol", 1, 2, 2, 2)
      .put("goldchest", 4, 4)
      .blk("sil", 12, 3, 14, 3)
      .put("safe", 10, 4)
      .blk("pla", 15, 3, 17, 3)
      .blk("pla", 16, 2, 17, 2)
      .blk("cop", 7, 3, 9, 3);
  },
  hunted: (a) => {
    const [z, id] = a.split("_");
    const o = z === "1x1";
    const n = o ? 8 : 18;
    const ox = o ? 10 : -4;
    if (id === "93") {
      const r = new Room(n, 5, { ox, oy: 8, sc: 2, amb: [0.2, 0.2, 0.28] })
        .wall("cave")
        .row("stone", -3, -1)
        .row("stone", 4, 7);
      for (let x = -3; x < n + 3; x++) {
        if (rnd(x, 1) > 0.55) r.blk("stone", x, 0);
        if (rnd(x, 2) > 0.72 && !(x > 0 && x < 5)) r.blk("stone", x, 3);
      }
      return r
        .blk(null, 0, 0, 4, 0)
        .torch(0, 2)
        .fill(2, 2)
        .fill(n - 3, 2, 0.6);
    }
    if (id === "552") {
      const r = new Room(n, 5, { ox, oy: 8, sc: 2 })
        .wall("gray")
        .row("gray", -3, -1)
        .row("gray", 4, 7)
        .blk("beam", o ? 3 : 5, 0, o ? 3 : 5, 3)
        .torch(0, 1)
        .fill(2, 2.2)
        .fill(n - 3, 2, 0.6);
      if (o) return r;
      return r
        .blk("beam", 17, 0, 17, 3)
        .torch(17, 1)
        .put("knight", 15, 4)
        .blk("web", 6, 0);
    }
    const r = new Room(n, 5, {
      ox,
      oy: 8,
      sc: 2,
      amb: [0.18, 0.2, 0.36],
      sky: [0.6, 0.66, 0.92],
    })
      .row("grass", 4)
      .row("dirt", 5, 7)
      .wall("fence", 0, 3, n + 2, 3);
    r.fill(2, 2, 0.8);
    if (o) return r.put("tiki", 0, 4, -4);
    return r.put("tiki", 5, 4).put("tree0", 13, 4).put("tiki", 17, 4);
  },
  camp: (z) => {
    const b = z === "3x1";
    const n = b ? 27 : 18;
    return new Room(n, 5, {
      ox: b ? -2 : -4,
      oy: 8,
      sc: 2,
      amb: [0.36, 0.37, 0.52],
      sky: [0.78, 0.84, 1.05],
    })
      .row("grass", 4)
      .row("dirt", 5, 7)
      .put("tree2", -2, 4)
      .put("fire0", b ? 18 : 13, 4)
      .put("tree0", b ? 24 : 15, 4, 10)
      .fill(b ? 3 : 1.6, 2, 0.85);
  },
  road: () => {
    const r = new Room(72, 5, {
      ox: 0,
      oy: 8,
      sc: 2,
      amb: [0.44, 0.45, 0.62],
      sky: [0.78, 0.84, 1.05],
    })
      .row("grass", 4)
      .row("dirt", 5, 7);
    for (const q of [0, 36]) {
      r.put("tree0", q + 1, 4)
        .put("post", q + 7, 4)
        .put("tree2", q + 10, 4)
        .wall("fence", q + 13, 3, q + 16, 3)
        .wall("wood", q + 18, -1, q + 25, 3)
        .blk("wood", q + 16, -1, q + 27, -1)
        .blk("red", q + 17, -2, q + 26, -2)
        .blk("beam", q + 18, 0, q + 18, 3)
        .blk("beam", q + 25, 0, q + 25, 3)
        .put("door", q + 17, 4)
        .put("books", q + 19, 4)
        .hang("brass", q + 22, 0)
        .put("table", q + 22, 4)
        .put("sun", q + 27, 4)
        .put("fire0", q + 30, 4)
        .put("tree0", q + 32, 4);
    }
    return r;
  },
  loadout: (z) => {
    const b = z === "3x2";
    const n = b ? 18 : 12;
    return new Room(n, 7, { ox: b ? -2 : -4, oy: 16, sc: 3 })
      .wall("gray")
      .row("gray", -3, -1)
      .row("gray", 6, 9)
      .hang("chand", b ? 8 : 4, 0, b ? -8 : 8)
      .blk("beam", b ? 6 : 3, 0, b ? 6 : 3, 5)
      .blk("beam", b ? 11 : 8, 0, b ? 11 : 8, 5)
      .torch(b ? 6 : 3, 3)
      .torch(b ? 11 : 8, 3)
      .fill(n / 2, 3.6, 0.9)
      .torch(0, 0)
      .torch(n - 1, 0)
      .put("sword", b ? 9 : 7, 6, b ? 16 : 0)
      .put("barrel", b ? 7 : 4, 6, b ? -6 : 0);
  },
  gear: () =>
    new Room(8, 11, { ox: 10, sc: 2 })
      .wall("gray")
      .row("wood", -3, 0)
      .row("gray", 10, 13)
      .blk("beam", 4, 1, 4, 9)
      .hang("lantern", 0, 1)
      .put("barrel", 0, 10, -10)
      .blk("web", 3, 1)
      .fill(1.8, 7.5)
      .fill(6, 5, 0.7),
  ores: oreRoom,
  hell: (z) => {
    const b = z === "4x2";
    const n = b ? 36 : 18;
    const sm = z === "2x1";
    const p = sm ? 3 : 7;
    const l = sm ? 4 : 9;
    const r = new Room(n, l + 2, {
      ox: b ? 0 : -4,
      oy: sm ? 8 : 0,
      sc: 2,
      amb: [0.34, 0.24, 0.24],
      sky: [1, 0.92, 0.88],
    }).row("ash", -3, -1);
    if (!sm) {
      for (let x = -M; x < n + M; x++) {
        if (rnd(x, 3) > 0.45) r.blk("ash", x, 0);
      }
    }
    r.blk("plat", -M, p, b ? 10 : 5, p);
    if (!sm) {
      const h = b ? 25 : 12;
      r.wall("hbr", h, 4, h + 3, l + 3)
        .blk("hbr", h - 1, 3, h + 4, 3)
        .blk("obs", h, 4, h, l + 3)
        .blk("obs", h + 3, 4, h + 3, l + 3)
        .fill(h + 2, 5.5, 0.8);
      if (b) {
        r.blk("ash", 31, l, n + 2, l + 4)
          .blk("ash", 33, l - 1, n + 2, l - 1)
          .blk("o58", 33, l, 34, l + 1);
      }
    }
    for (let x = -2; x < n + 2; x += 2) {
      r.lights.push([x, l + 0.3, [1.2, 0.62, 0.26, 0, 0, 1]]);
    }
    return r.fill(b ? 9 : 4, p - 2, 0.8);
  },
  title: () =>
    new Room(18, 11, {
      ox: -4,
      sc: 2,
      amb: [0.2, 0.22, 0.4],
      sky: [0.78, 0.84, 1.05],
    })
      .row("grass", 10)
      .row("dirt", 11, 13)
      .put("tree0", -2, 10)
      .put("tree2", 15, 10, 8)
      .fill(0, 4, 0.7)
      .fill(17, 4, 0.7),
};

function townRoom(a: string) {
  const [, rowsRaw, scRaw, flat] = a.split("_");
  const rows = Number(rowsRaw);
  const sc = Number(scRaw);
  const f = flat === "1";
  const big = sc === 3;
  let n = 18;
  if (f) n = sc === 1 ? 72 : 36;
  else if (big) n = 12;
  else if (sc === 1) n = 36;
  let fls = [10];
  if (big) fls = [6];
  else if (sc === 1) {
    fls = f ? [5, 10] : [6, 11, 16, 21];
    if (!f && rows !== 4) fls = fls.slice(4 - rows);
  } else if (f) fls = [4];
  else if (rows === 2) fls = [5, 10];
  let oy = 0;
  if (big) oy = 16;
  else if (f && sc === 1) oy = -8;
  else if (f) oy = 8;
  const r = new Room(n, fls[fls.length - 1] + 1, {
    ox: f ? 0 : -4,
    oy,
    sc,
    amb: [0.6, 0.56, 0.58],
  }).wall("wood");
  const wallsOf = ["wood", "gray", "plank", "red"];
  let gap = 4;
  if (sc === 1) gap = f ? 5 : 4;
  else if (big) gap = 6;
  const top = fls[0] - gap - 1;
  const open = big || (f && sc === 2);
  r.row("wood", -M, Math.max(top, open ? -1 : top));
  fls.forEach((y, q) => {
    const y0 = q ? fls[q - 1] + 1 : Math.max(top + 1, open ? 0 : top + 1);
    let k = 2;
    if (f) k = sc === 1 ? 6 : 4;
    else if (!big && sc === 1) k = 3;
    const cw = n / k;
    for (let i = 0; i < k; i++) {
      const x0 = Math.round(i * cw);
      const x1 = Math.round((i + 1) * cw) - 1;
      const p = (i + q * 2 + (f ? 0 : q)) % 4;
      r.wall(wallsOf[p], i ? x0 : -M, y0, i === k - 1 ? n + M - 1 : x1, y - 1);
      if (i) r.blk("beam", x0, y0, x0, y - 1);
      const m = (x0 + x1) >> 1;
      if ((i + q) % 2 === 0 && (sc === 1 || !f)) r.hang("chand", m - 1, y0);
      else r.hang(["lantern", "brass", "caged"][(i + q) % 3], m, y0);
      const decor =
        sc === 2
          ? [
              ["pot", "barrel"],
              ["clay", "clay2"],
              ["crate", "keg"],
              ["pot", "barrel"],
            ]
          : [
              ["books", "clock"],
              ["furnace", "barrel"],
              ["piano", "clay"],
              ["loom", "keg"],
            ];
      const [first, second] = decor[p];
      if (sc === 1) {
        r.put(first, x0 + 1, y);
        r.put(second, x1 - 1, y);
      } else {
        r.put(second, x1 - 1, y, 2);
        if (big) r.put(first, x0 + (i ? 1 : 0), y);
      }
      r.blk("web", i ? x0 + 1 : -1, y0);
    }
    r.row("wood", y, q === fls.length - 1 ? y + 3 : y);
  });
  return r;
}

const VEIN_SHAPES = [
  ".##.|####|.###",
  "##..|###.|.###",
  "..##|.###|###.",
  ".#..|###.|.###",
  ".###|####|#.#.",
  ".##.|.###|##..",
  "###.|.###|..#.",
];

function oreRoom(a: string) {
  const [z, ...ids] = a.split("_");
  const b = z === "4x2";
  const n = b ? 36 : 18;
  const r = new Room(n, 11, {
    ox: b ? 0 : -4,
    sc: 2,
    amb: [0.42, 0.41, 0.5],
  })
    .wall("cave")
    .row("stone", -3, 3)
    .row("stone", 8, 13);
  for (let x = -M; x < n + M; x++) {
    if (rnd(x, 7) > 0.7) r.blk("stone", x, 4);
  }
  r.blk("stone", -3, 4, -1, 7).blk("stone", n, 4, n + 2, 7);
  const vein: [number, number][] = [];
  VEINS[z].slice(0, ids.length).forEach(([x, y], i) => {
    VEIN_SHAPES[(i * 3 + (i % 2)) % 7].split("|").forEach((line, dy) => {
      [...line].forEach((c, dx) => {
        if (c !== "#") return;
        r.blk(`o${ids[i]}`, x + dx, y + dy);
        vein.push([x + dx, y + dy]);
      });
    });
  });
  for (const [x, y] of vein) {
    for (let dx = -1; dx < 2; dx++) {
      for (let dy = -1; dy < 2; dy++) {
        const px = x + dx;
        const py = y + dy;
        const key = `${px},${py}`;
        if (
          r.blocks[key] === "stone" &&
          (py < 3 || py > 8) &&
          (!dx || !dy || rnd(px, py, 4) > 0.6)
        ) {
          r.blocks[key] = "dirt";
        }
      }
    }
  }
  const ore = (x: number, y: number) => r.isOre(`${x},${y}`);
  const flanked = (x: number, y: number) => ore(x - 1, y) || ore(x + 1, y);
  for (let x = -M; x < n + M; x++) {
    for (const [y, s] of [
      [2, -1],
      [9, 1],
    ]) {
      if (
        r.blocks[`${x},${y}`] !== "dirt" ||
        flanked(x, y) ||
        ore(x, y + s) ||
        rnd(x, y, 6) <= 0.3
      ) {
        continue;
      }
      r.blocks[`${x},${y}`] = "stone";
      if (!flanked(x, y + s) && !ore(x, y + 2 * s) && rnd(x, y, 8) > 0.5) {
        r.blocks[`${x},${y + s}`] = "stone";
      }
    }
  }
  r.torch(b ? 6 : 4, 5)
    .put("clay", b ? 31 : 15, 8)
    .fill(b ? 3 : 2, 6, 0.85);
  if (b) r.torch(22, 5).torch(30, 5).put("crate", 28, 8);
  return r;
}

export function paintRoom(
  kind: string,
  arg: string,
  images: RoomImages,
  canvases: RoomCanvases
): RoomEffect[] {
  const effects = ROOMS[kind](arg).draw(images, canvases);
  if (canvases.day) {
    const day = ROOMS[kind](arg);
    day.daylight(canvases.day);
  }
  return effects;
}

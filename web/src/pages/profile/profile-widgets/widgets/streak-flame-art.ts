import {
  DIM_COLOR,
  mixHex,
} from "@renderer/components/gamification/gamification-colors";

export const FLAME_GRID = 20;

type Cells = number[][];
type Spot = readonly [number, number];

interface FlameTier {
  silhouette: "spark" | "mid" | "small";
  offsetX?: number;
  offsetY?: number;
  tones: number;
  hollow?: boolean;
  dots?: readonly Spot[];
  gleam?: boolean;
  flicker?: number;
  tail?: boolean;
  sideTail?: boolean;
  shine?: boolean;
  embers?: number;
  sparkles?: boolean;
}

const SILHOUETTES = {
  spark: [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "........#.......",
    ".......##.......",
    ".......###......",
    "......####......",
    "......#####.....",
    "......#####.....",
    ".......###......",
    "................",
    "................",
  ],
  mid: [
    "......#.....",
    "......##....",
    ".....###....",
    ".....####.#.",
    "....#####.##",
    "...#########",
    "...#########",
    "..##########",
    "..##########",
    "..#########.",
    "...#######..",
    ".....###....",
  ],
  small: [
    "................",
    "................",
    ".......#........",
    ".......##.......",
    "......###.......",
    "......####..#...",
    ".....#####..##..",
    ".....######.##..",
    "....##########..",
    "....##########..",
    "...###########..",
    "...###########..",
    "...##########...",
    "....#########...",
    ".....#######....",
    ".......###......",
  ],
};

const TAIL: Spot[][] = [
  [
    [12, 5],
    [12, 6],
    [13, 6],
    [12, 7],
    [13, 7],
  ],
  [
    [13, 4],
    [12, 5],
    [13, 5],
    [12, 6],
    [13, 6],
    [12, 7],
    [13, 7],
  ],
  [
    [12, 6],
    [12, 7],
    [13, 7],
  ],
  [
    [12, 4],
    [12, 5],
    [13, 5],
    [12, 6],
    [13, 6],
    [12, 7],
    [13, 7],
  ],
];
const TAIL_SEQUENCE = [0, 1, 3, 1, 0, 2];

const SIDE_TAIL: Spot[][] = [
  [
    [2, 6],
    [2, 7],
    [3, 7],
    [4, 7],
    [2, 8],
    [3, 8],
    [2, 9],
    [3, 9],
  ],
  [
    [1, 4],
    [1, 5],
    [2, 5],
    [1, 6],
    [2, 6],
    [3, 6],
    [4, 6],
    [2, 7],
    [3, 7],
    [4, 7],
    [2, 8],
    [3, 8],
    [2, 9],
    [3, 9],
  ],
  [
    [3, 7],
    [2, 8],
    [3, 8],
    [2, 9],
    [3, 9],
  ],
  [
    [2, 4],
    [2, 5],
    [3, 5],
    [2, 6],
    [3, 6],
    [4, 6],
    [2, 7],
    [3, 7],
    [4, 7],
    [2, 8],
    [3, 8],
    [2, 9],
    [3, 9],
  ],
];
const SIDE_TAIL_SEQUENCE = [2, 0, 1, 3, 1, 0, 0];

export const FLAME_TIERS: FlameTier[] = [
  { silhouette: "small", tones: 1, hollow: true },
  {
    silhouette: "spark",
    tones: 2,
    dots: [
      [8, 7],
      [13, 9],
    ],
  },
  { silhouette: "mid", offsetX: 3, offsetY: 6, tones: 2 },
  { silhouette: "small", tones: 3, gleam: true, flicker: 4, tail: true },
  {
    silhouette: "small",
    tones: 4,
    gleam: true,
    flicker: 4,
    tail: true,
    sideTail: true,
    shine: true,
    embers: 2,
  },
  {
    silhouette: "small",
    tones: 4,
    gleam: true,
    flicker: 5,
    tail: true,
    sideTail: true,
    shine: true,
    embers: 3,
    sparkles: true,
  },
];

const WHITE = "#ffffff";
const INK = "#141414";
const AXES: Spot[] = [
  [1, 0],
  [-1, 0],
  [0, 1],
  [0, -1],
];

export const flamePalette = (accent: string, tones: number) => {
  if (tones <= 1) return [accent];
  if (tones === 2) return [accent, mixHex(accent, WHITE, 0.45)];
  if (tones === 3) {
    return [mixHex(accent, INK, 0.25), accent, mixHex(accent, WHITE, 0.5)];
  }
  return [mixHex(accent, INK, 0.3), accent, mixHex(accent, WHITE, 0.5), WHITE];
};

const blank = (): Cells =>
  Array.from({ length: FLAME_GRID }, () => new Array(FLAME_GRID).fill(0));

const inside = (x: number, y: number) =>
  x >= 0 && x < FLAME_GRID && y >= 0 && y < FLAME_GRID;

function gridOf(rows: string[], offsetX: number, offsetY: number) {
  const cells = blank();
  rows.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      if (row[x] === "#" && inside(x + offsetX, y + offsetY)) {
        cells[y + offsetY][x + offsetX] = 1;
      }
    }
  });
  return cells;
}

function boundsOf(cells: Cells) {
  let top = FLAME_GRID;
  let bottom = -1;
  let left = FLAME_GRID;
  let right = -1;
  cells.forEach((row, y) =>
    row.forEach((value, x) => {
      if (!value) return;
      top = Math.min(top, y);
      bottom = Math.max(bottom, y);
      left = Math.min(left, x);
      right = Math.max(right, x);
    })
  );
  return { top, bottom, left, right };
}

function sway(cells: Cells, frame: number, rows: number) {
  const { top } = boundsOf(cells);
  return cells.map((row, y) => {
    const k = y - top;
    if (k < 0 || k >= rows) return row;
    const shift = Math.round(
      Math.sin(frame * 0.9 + k * 0.8) * 1.2 * (1 - k / rows)
    );
    if (!shift) return row;
    const moved = new Array(FLAME_GRID).fill(0);
    row.forEach((value, x) => {
      if (value && x + shift >= 0 && x + shift < FLAME_GRID) {
        moved[x + shift] = 1;
      }
    });
    return moved;
  });
}

function depthOf(cells: Cells) {
  const depth: number[][] = cells.map((row) =>
    row.map((value) => (value ? 99 : -1))
  );
  for (let pass = 0; pass < 4; pass++) {
    for (let y = 0; y < FLAME_GRID; y++) {
      for (let x = 0; x < FLAME_GRID; x++) {
        if (depth[y][x] !== 99) continue;
        const edge = AXES.some(([dx, dy]) => {
          const value = (depth[y + dy] ?? [])[x + dx];
          return (
            value === undefined ||
            value === -1 ||
            (value !== 99 && value < pass)
          );
        });
        if (edge) depth[y][x] = pass;
      }
    }
  }
  return depth.map((row) => row.map((value) => (value === 99 ? 4 : value)));
}

export function flamePixels(tier: FlameTier, frame: number, accent: string) {
  const pixels = new Map<string, string>();
  const put = (x: number, y: number, color: string) => {
    if (inside(x, y)) pixels.set(`${x},${y}`, color);
  };
  const offsetX = tier.offsetX ?? 2;
  const offsetY = tier.offsetY ?? 3;
  let cells = gridOf(SILHOUETTES[tier.silhouette], offsetX, offsetY);
  if (tier.flicker) cells = sway(cells, frame, tier.flicker);
  if (tier.tail) {
    for (let y = 3; y <= 7; y++) {
      for (let x = 12; x <= 14; x++) cells[y + offsetY][x + offsetX] = 0;
    }
    TAIL[TAIL_SEQUENCE[frame % TAIL_SEQUENCE.length]].forEach(([x, y]) => {
      cells[y + offsetY][x + offsetX] = 1;
    });
  }
  if (tier.sideTail) {
    for (let y = 4; y <= 9; y++) {
      for (let x = 0; x <= (y <= 7 ? 4 : 3); x++) {
        cells[y + offsetY][x + offsetX] = 0;
      }
    }
    SIDE_TAIL[SIDE_TAIL_SEQUENCE[frame % SIDE_TAIL_SEQUENCE.length]].forEach(
      ([x, y]) => {
        cells[y + offsetY][x + offsetX] = 1;
      }
    );
  }
  const depth = depthOf(cells);
  const bounds = boundsOf(cells);
  const palette = tier.hollow ? [DIM_COLOR] : flamePalette(accent, tier.tones);
  const last = palette.length - 1;
  let gleam: Spot | null = null;
  for (let y = 0; y < FLAME_GRID; y++) {
    for (let x = 0; x < FLAME_GRID; x++) {
      const level = depth[y][x];
      if (level < 0 || (tier.hollow && level > 0)) continue;
      const sparkle =
        tier.shine && level >= 1 && (((x - y + frame) % 11) + 11) % 11 === 0;
      put(x, y, sparkle ? WHITE : palette[Math.min(level, last)]);
      if (
        tier.gleam &&
        level === 1 &&
        (!gleam || x + y < gleam[0] + gleam[1])
      ) {
        gleam = [x, y];
      }
    }
  }
  if (gleam) put(gleam[0], gleam[1], WHITE);
  (tier.dots ?? []).forEach(([x, y]) => put(x, y, palette[0]));
  for (let i = 0; i < (tier.embers ?? 0); i++) {
    const span = Math.max(1, bounds.right - bounds.left - 1);
    const startX = bounds.left + 1 + ((i * 5 + 2) % span);
    const phase = (frame + i * 3) % 7;
    const y = bounds.top + 2 - phase;
    const x = startX + Math.round(Math.sin((frame + i * 2) * 0.7));
    if (y <= bounds.top && y >= 0 && !(cells[y] ?? [])[x]) {
      const pick = phase < 4 ? 2 : phase < 6 ? 1 : 0;
      put(x, y, palette[Math.min(pick, last)]);
    }
  }
  if (tier.sparkles) {
    const spots: Spot[] = [
      [bounds.left - 2, bounds.top + 3],
      [bounds.right + 2, bounds.top + 7],
      [bounds.left - 1, bounds.bottom - 4],
      [bounds.right + 1, bounds.top],
    ];
    spots.forEach(([x, y], i) => {
      const phase = (frame + i * 2) % 8;
      if (phase === 0 || phase === 2) put(x, y, WHITE);
      else if (phase === 1) {
        put(x, y, WHITE);
        AXES.forEach(([dx, dy]) =>
          put(x + dx, y + dy, palette[last - 1] ?? palette[0])
        );
      }
    });
  }
  return pixels;
}

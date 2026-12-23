import type { Re4Screen } from "./re4-settings-model";
import type { Re4Save } from "./re4-types";
import layoutJson from "./typewriter-layout.json";

type Matrix = readonly number[];
type Placed = [
  texture: number | number[],
  matrix: number[],
  w: number,
  h: number,
  alpha: number,
  additive: number,
  group: number,
];
type RowUnit = [
  id: string,
  texture: number | number[],
  matrix: number[],
  w: number,
  h: number,
  alpha: number | number[],
  additive: number,
];
interface NearLayer {
  items: Placed[];
  rails: number[][];
  lever: number[][];
  tri: number[][];
}
interface Layout {
  far: Placed[];
  list: {
    rest: number[];
    anchors: number[][];
    bar: { t: number; w: number; h: number; draw: [number, number[]][] };
    open: number[];
    down: number[];
    up: number[];
  };
  row: RowUnit[];
  near: Record<Re4Screen, NearLayer>;
}

// The save list of the game's typewriter (ss/cmn/save_e.dat): layout units are y up with the
// origin at the centre, and tracks hold one value per half frame of the 30 Hz game.
const LAYOUT = layoutJson as unknown as Layout;

export const SLOTS = 20;
export const VISIBLE_ROWS = [1, 2, 3, 4, 5] as const;
export const SELECTED_ROW = 3;
const DRAWN_ROWS = 7;
const TEXTURES = 48;

const CROP = { x: 5.25, y: -0.2, w: 641.5, h: 370.6 };
const MARGIN = 16;
const STEP_FRAMES = 5;
const OPEN_LIST_FRAMES = 14;
const FPS = 30;
const FADE_RATE = 0.5;
const FADE_HALF_FRAMES = 160;
const KNOB_LAST = 4;
const COLON = 11;
const MAX_PENDING = 2;
const MIN_DENSITY = 2;
const FIRST_ROW_REACH = 18;

const UNIT = {
  saves: 0xa,
  hours: 0xc,
  minutes: 0xf,
  seconds: 0x12,
  round: 0x14,
  slot: 2,
};

const multiply = (p: Matrix, q: Matrix): number[] => [
  p[0] * q[0] + p[2] * q[1],
  p[1] * q[0] + p[3] * q[1],
  p[0] * q[2] + p[2] * q[3],
  p[1] * q[2] + p[3] * q[3],
  p[0] * q[4] + p[2] * q[5] + p[4],
  p[1] * q[4] + p[3] * q[5] + p[5],
];

const trackPosition = (length: number, frame: number) => {
  const at = Math.max(0, Math.min(length - 1, frame * 2));
  const index = Math.floor(at);
  return { index, next: Math.min(index + 1, length - 1), rest: at - index };
};

const sample = (track: readonly number[], frame: number) => {
  const { index, next, rest } = trackPosition(track.length, frame);
  return track[index] + (track[next] - track[index]) * rest;
};

const sampleMatrix = (track: readonly number[][], frame: number) => {
  const { index, next, rest } = trackPosition(track.length, frame);
  return track[index].map(
    (value, k) => value + (track[next][k] - value) * rest
  );
};

const lastOf = <T>(track: readonly T[]) => track[track.length - 1];

interface RowDraw {
  unit: RowUnit;
  digit: number;
}

const LABELS: Readonly<Record<string, readonly string[]>> = {
  typewriter: ["07"],
  chapter_end: ["06"],
  final: ["19"],
  new_round: ["newround", "cleared"],
  corrupt: ["20"],
};

function rowDraws(index: number, save: Re4Save | undefined): RowDraw[] {
  const shown = new Map<string, number>();
  const show = (id: string, digit = 0) => shown.set(id, digit);
  const showNumber = (value: number, ones: number, digits: number) => {
    let rest = Math.floor(value);
    for (let i = 0; i < digits; i++) {
      show((ones - i).toString(16).padStart(2, "0"), rest % 10);
      rest = Math.floor(rest / 10);
    }
  };
  showNumber(index + 1, UNIT.slot, 2);
  if (save) {
    if (save.kind) LABELS[save.kind].forEach((id) => show(id));
    if (save.chapter) {
      const [part, section] = save.chapter.split("-");
      if (part === "sw") {
        show("05", Number(section));
      } else {
        show("03", Number(part));
        show("04");
        show("05", Number(section));
      }
    }
    if (save.kind !== "corrupt") {
      const seconds = Math.floor(save.playtimeSeconds);
      showNumber(save.saves, UNIT.saves, 3);
      showNumber(seconds / 3600, UNIT.hours, 2);
      show("0d", COLON);
      showNumber((seconds / 60) % 60, UNIT.minutes, 2);
      show("10", COLON);
      showNumber(seconds % 60, UNIT.seconds, 2);
      showNumber(save.round, UNIT.round, 2);
    }
    show(save.professional ? "18" : "17");
  }
  return LAYOUT.row.flatMap((unit) => {
    const digit = shown.get(unit[0]);
    return digit === undefined ? [] : [{ unit, digit }];
  });
}

const scaleOf = (w: number, h: number) =>
  Math.min((w - MARGIN) / CROP.w, (h - MARGIN) / CROP.h);

export interface RowBox {
  row: number;
  left: number;
  top: number;
  width: number;
  height: number;
}

export function rowBoxes(w: number, h: number): RowBox[] {
  const k = scaleOf(w, h);
  const { anchors, bar, rest } = LAYOUT.list;
  const y = (value: number) => h / 2 - k * (value - CROP.y);
  const left = w / 2 + k * (rest[0] + anchors[0][0] - bar.w / 2 - CROP.x);
  return VISIBLE_ROWS.map((row) => {
    const at = anchors[row][1];
    const isFirst = row === VISIBLE_ROWS[0];
    const isLast = row === lastOf(VISIBLE_ROWS);
    const top = isFirst ? at + FIRST_ROW_REACH : (anchors[row - 1][1] + at) / 2;
    const bottom = isLast
      ? at - FIRST_ROW_REACH
      : (at + anchors[row + 1][1]) / 2;
    return {
      row,
      left,
      top: y(top),
      width: bar.w * k,
      height: y(bottom) - y(top),
    };
  });
}

export const slotAt = (cursor: number, row: number) =>
  (((cursor - SELECTED_ROW + row) % SLOTS) + SLOTS) % SLOTS;

const isStill = () =>
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

interface ScreenOptions {
  canvas: HTMLCanvasElement;
  textureUrl: (index: number) => string;
  cursor: number;
  onCursor: (cursor: number) => void;
}

export class TypewriterScreen {
  private readonly canvas: HTMLCanvasElement;
  private readonly context: CanvasRenderingContext2D | null;
  private readonly images: HTMLImageElement[];
  private readonly onCursor: (cursor: number) => void;
  private readonly startedAt = performance.now();
  private rows: RowDraw[][] = [];
  private fading: boolean[] = [];
  private mode: Re4Screen = "load";
  private size = { w: 0, h: 0, density: 1 };
  private cursor: number;
  private pending = 0;
  private step: { direction: number; at: number } | null = null;
  private openedAt: number | null = null;
  private hasOpened = false;
  private isVisible = false;
  private knob = 0;
  private knobTurnedAt: number | null = null;
  private frame = 0;

  constructor({ canvas, textureUrl, cursor, onCursor }: ScreenOptions) {
    this.canvas = canvas;
    this.context = canvas.getContext("2d");
    this.cursor = cursor;
    this.onCursor = onCursor;
    this.images = Array.from({ length: TEXTURES }, (_, index) => {
      const image = new Image();
      image.decoding = "async";
      image.onload = this.handleLoad;
      image.onerror = this.handleLoad;
      image.src = textureUrl(index);
      return image;
    });
  }

  dispose() {
    cancelAnimationFrame(this.frame);
    this.frame = 0;
    for (const image of this.images) {
      image.onload = null;
      image.onerror = null;
    }
  }

  setSaves(saves: readonly Re4Save[]) {
    const bySlot = new Map(saves.map((save) => [save.slot - 1, save]));
    this.rows = Array.from({ length: SLOTS }, (_, index) =>
      rowDraws(index, bySlot.get(index))
    );
    this.fading = Array.from(
      { length: SLOTS },
      (_, index) => bySlot.get(index)?.kind === "new_round"
    );
    this.kick();
  }

  setMode(mode: Re4Screen) {
    this.mode = mode;
    this.kick();
  }

  resize(w: number, h: number, zoom: number) {
    const density = Math.max(MIN_DENSITY, window.devicePixelRatio || 1) * zoom;
    this.size = { w, h, density };
    this.kick();
  }

  setVisible(isVisible: boolean) {
    this.isVisible = isVisible;
    this.maybeOpen();
    this.kick();
  }

  move(rows: number) {
    this.pending = Math.max(
      -MAX_PENDING,
      Math.min(MAX_PENDING, this.pending + rows)
    );
    this.kick();
  }

  private readonly handleLoad = () => {
    this.maybeOpen();
    this.kick();
  };

  private maybeOpen() {
    if (this.hasOpened || !this.isVisible) return;
    if (!this.images.every((image) => image.complete)) return;
    this.hasOpened = true;
    if (!isStill()) this.openedAt = performance.now();
  }

  private kick() {
    if (!this.frame) this.frame = requestAnimationFrame(this.tick);
  }

  private readonly tick = (now: number) => {
    this.frame = 0;
    const since = (at: number) => ((now - at) * FPS) / 1000;
    const { rails } = LAYOUT.near.load;
    if (this.openedAt !== null && since(this.openedAt) >= rails.length / 2) {
      this.openedAt = null;
    }
    if (this.step && since(this.step.at) >= STEP_FRAMES) this.step = null;
    const isOpening =
      this.openedAt !== null && since(this.openedAt) < OPEN_LIST_FRAMES;
    if (!this.step && this.pending && !isOpening) this.advance(now);
    if (this.knobTurnedAt !== null) {
      this.knob = Math.max(
        0,
        Math.min(KNOB_LAST, Math.floor(since(this.knobTurnedAt)))
      );
      if (this.knob >= KNOB_LAST) this.knobTurnedAt = null;
    }
    this.draw(now);
    const isMoving =
      this.openedAt !== null ||
      this.step !== null ||
      this.pending !== 0 ||
      this.knobTurnedAt !== null;
    const isFading =
      !isStill() &&
      VISIBLE_ROWS.some((row) => this.fading[slotAt(this.cursor, row)]);
    if (isMoving || (this.isVisible && isFading)) this.kick();
  };

  private advance(now: number) {
    const direction = Math.sign(this.pending);
    this.pending -= direction;
    this.cursor = slotAt(this.cursor, SELECTED_ROW + direction);
    const still = isStill();
    if (direction > 0) {
      this.knob = 0;
      this.knobTurnedAt = null;
    } else if (still) {
      this.knob = KNOB_LAST;
      this.knobTurnedAt = null;
    } else {
      this.knobTurnedAt = now;
    }
    this.step = still ? null : { direction, at: now };
    this.onCursor(this.cursor);
  }

  private put(
    base: Matrix,
    texture: number,
    matrix: Matrix,
    w: number,
    h: number,
    alpha: number,
    isAdditive: boolean
  ) {
    const { context } = this;
    const image = this.images[texture];
    if (!context || !image?.naturalWidth || alpha <= 0) return;
    const sx = w / image.naturalWidth;
    const sy = h / image.naturalHeight;
    const [a, b, c, d, e, f] = multiply(base, [
      matrix[0] * sx,
      matrix[1] * sx,
      matrix[2] * sy,
      matrix[3] * sy,
      matrix[4],
      matrix[5],
    ]);
    context.setTransform(a, b, c, d, e, f);
    context.globalAlpha = Math.min(1, alpha);
    context.globalCompositeOperation = isAdditive ? "lighter" : "source-over";
    context.drawImage(image, 0, 0);
  }

  private draw(now: number) {
    const { canvas, context, size } = this;
    if (!context || !size.w || !size.h) return;
    const width = Math.round(size.w * size.density);
    const height = Math.round(size.h * size.density);
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.globalAlpha = 1;
    context.globalCompositeOperation = "source-over";
    context.fillStyle = "#000";
    context.fillRect(0, 0, width, height);
    context.imageSmoothingEnabled = true;
    context.imageSmoothingQuality = "high";

    const k = scaleOf(size.w, size.h);
    const base = [
      k * size.density,
      0,
      0,
      -k * size.density,
      (size.w / 2 - k * CROP.x) * size.density,
      (size.h / 2 + k * CROP.y) * size.density,
    ];
    for (const [texture, matrix, w, h, alpha, additive] of LAYOUT.far) {
      this.put(base, texture as number, matrix, w, h, alpha, additive === 1);
    }
    this.drawList(base, now);
    this.drawNear(base, now);
  }

  private get isWaiting() {
    return !this.hasOpened && !isStill();
  }

  private framesSince(at: number, now: number) {
    return ((now - at) * FPS) / 1000;
  }

  private drawList(base: Matrix, now: number) {
    const { anchors, bar, down, open, rest, up } = LAYOUT.list;
    const { step } = this;
    let [x, y] = rest;
    if (this.isWaiting) x = open[0];
    if (this.openedAt !== null) {
      x = sample(open, this.framesSince(this.openedAt, now));
    }
    if (step) {
      const track = step.direction > 0 ? down : up;
      y = sample(track, this.framesSince(step.at, now));
    }
    const isDropping = step !== null && step.direction < 0;
    const list = multiply(base, [1, 0, 0, 1, x, y]);
    for (const [row, matrix] of bar.draw) {
      if (isDropping && row === 0) continue;
      this.put(list, bar.t, matrix, bar.w, bar.h, 1, false);
    }
    const fade = isStill()
      ? 0
      : Math.floor(this.framesSince(this.startedAt, now) * FADE_RATE * 2) %
        FADE_HALF_FRAMES;
    for (let row = DRAWN_ROWS - 1; row >= 0; row--) {
      if (isDropping && row === 0) continue;
      const [ax, ay] = anchors[row];
      const at = multiply(list, [1, 0, 0, 1, ax, ay]);
      for (const { unit, digit } of this.rows[slotAt(this.cursor, row)] ?? []) {
        const [, texture, matrix, w, h, alpha, additive] = unit;
        this.put(
          at,
          Array.isArray(texture) ? texture[digit] : texture,
          matrix,
          w,
          h,
          Array.isArray(alpha) ? (alpha[Math.max(0, fade)] ?? 0) / 255 : alpha,
          additive === 1
        );
      }
    }
  }

  private drawNear(base: Matrix, now: number) {
    const near = LAYOUT.near[this.mode];
    const { step } = this;
    let rails = lastOf(near.rails);
    if (this.isWaiting) rails = near.rails[0];
    if (this.openedAt !== null) {
      rails = sampleMatrix(near.rails, this.framesSince(this.openedAt, now));
    }
    let lever = lastOf(near.lever);
    let triangle = lastOf(near.tri);
    if (step && step.direction > 0) {
      const frame = this.framesSince(step.at, now);
      lever = sampleMatrix(near.lever, frame);
      triangle = sampleMatrix(near.tri, frame);
    }
    const groups = [
      base,
      multiply(base, rails),
      multiply(base, lever),
      multiply(base, triangle),
    ];
    for (const item of near.items) {
      const [texture, matrix, w, h, alpha, additive, group] = item;
      this.put(
        groups[group],
        Array.isArray(texture) ? texture[this.knob] : texture,
        matrix,
        w,
        h,
        alpha,
        additive === 1
      );
    }
  }
}

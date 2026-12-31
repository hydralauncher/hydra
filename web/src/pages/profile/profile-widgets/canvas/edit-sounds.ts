import { DOT_STEP } from "./dot-field";
import {
  playScore,
  type Air,
  type Grain,
  type Hit,
  type Score,
  type StopSound,
  type Voice,
} from "./edit-sound-player";

export type LandingSound = "drop" | "deny" | "add" | "resize";

interface Point {
  x: number;
  y: number;
}

interface Spark {
  at: number;
  x: number;
  weight: number;
}

const LANDING_VOICES: Record<LandingSound, Voice> = {
  drop: "drop",
  deny: "deny",
  add: "add",
  resize: "fit",
};

const GRAIN_SHARE = 0.38;
const PAN_WIDTH = 0.55;
const NORMAL_AREA = 560 * 352;
const DOT_INSET = DOT_STEP / 2;
const SPARK_BINS = 40;

const ENTER_MS = 750;
const ENTER_GRAINS = 95;
const HIDDEN_DOT_WEIGHT = 0.12;
const WAVE_FRONT = DOT_STEP * 4;
const SWELL_MS = 800;
const SWELL_LANDS_AT = 640;
const SETTLE_AT = 70;
const BAR_LEAVES_MS = 300;
const PICK_MS = 300;
const SHIFT_MS = 320;
const DUST_MS = 420;
const LAND_AIR_MS = 520;
const RESIZE_MS = 320;
const FLIGHT_ARC = 36;

const BIN_RIGHT = 24;
const BIN_TOP = 25;
const CUT_BAND = 0.5;
const PEAK_CUT = 0.48;
const GROWN_AT = 0.85;

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

const samples = (count: number, valueAt: (share: number) => number) =>
  Array.from({ length: count }, (_, i) => valueAt(i / (count - 1)));

const panAt = (x: number) =>
  clamp((x / window.innerWidth) * 2 - 1, -1, 1) * PAN_WIDTH;

const middleOf = (rect: DOMRect) => rect.left + rect.width / 2;

const sizeOf = ({ width, height }: DOMRect) =>
  clamp((width * height) / NORMAL_AREA, 0.15, 2);

const isOnScreen = ({ top, bottom }: DOMRect) =>
  top < window.innerHeight && bottom > 0;

const shareOf = (count: number) => 1 / Math.sqrt(Math.max(1, count));

const cubicBezier =
  (x1: number, y1: number, x2: number, y2: number) => (x: number) => {
    const along = (u: number, a: number, b: number) =>
      3 * u * (1 - u) ** 2 * a + 3 * u * u * (1 - u) * b + u ** 3;
    let low = 0;
    let high = 1;
    for (let i = 0; i < 24; i++) {
      const middle = (low + high) / 2;
      if (along(middle, x1, x2) < x) low = middle;
      else high = middle;
    }
    return along((low + high) / 2, y1, y2);
  };

const SLAB_EASE = cubicBezier(0.22, 1, 0.36, 1);
const GLIDE_EASE = cubicBezier(0.55, 0, 0.85, 0.45);
const BAR_EASE = cubicBezier(0.5, 0, 0.8, 0.4);

const speedOf = (ease: (share: number) => number, count = 48) => {
  const steps = Array.from({ length: count }, (_, i) =>
    Math.max(0, ease((i + 1) / count) - ease(i / count))
  );
  const top = Math.max(...steps) || 1;
  return steps.map((step) => (step / top) ** 0.8);
};

const SLAB_SPEED = speedOf(SLAB_EASE);
const GLIDE_SPEED = speedOf(GLIDE_EASE);
const BAR_SPEED = [...speedOf(BAR_EASE), 0.7, 0.3, 0];
const SWELL_SHAPE = samples(
  40,
  (share) => Math.sin(Math.PI * share ** 0.75) ** 2
);
const LAND_SHAPE = samples(
  40,
  (share) => Math.min(1, share * 19.5) * (1 - SLAB_EASE(share)) ** 0.7
);

const smooth = (values: number[], reach: number) =>
  values.map((_, i) => {
    const near = values.slice(Math.max(0, i - reach), i + reach + 1);
    return near.reduce((sum, value) => sum + value, 0) / near.length;
  });

const pickSome = <T>(list: T[], max: number) => {
  if (list.length <= max) return list;
  const step = list.length / max;
  return Array.from(
    { length: max },
    (_, i) => list[Math.floor((i + Math.random()) * step)]
  );
};

const eachDot = (
  area: { left: number; top: number; right: number; bottom: number },
  visit: (x: number, y: number) => void
) => {
  for (let y = area.top + DOT_INSET; y < area.bottom; y += DOT_STEP) {
    for (let x = area.left + DOT_INSET; x < area.right; x += DOT_STEP) {
      visit(x, y);
    }
  }
};

interface SparkleOptions {
  ms: number;
  delay: number;
  grains: number;
  gain: number;
  rise: number;
}

function sparkle(
  sparks: Spark[],
  { ms, delay, grains, gain, rise }: SparkleOptions
) {
  const weights = new Array<number>(SPARK_BINS).fill(0);
  const places = new Array<number>(SPARK_BINS).fill(0);
  for (const { at, x, weight } of sparks) {
    const bin = clamp(Math.floor((at / ms) * SPARK_BINS), 0, SPARK_BINS - 1);
    weights[bin] += weight;
    places[bin] += weight * x;
  }
  const crowd = smooth(weights, 2);
  const top = Math.max(...crowd) || 1;
  let pan = 0;
  const path = places.map((place, bin) => {
    if (weights[bin]) pan = panAt(place / weights[bin]);
    return pan;
  });
  const heard = sparks
    .filter(({ weight }) => Math.random() < weight)
    .sort((a, b) => a.at - b.at);
  return {
    grains: pickSome(
      heard,
      Math.max(6, Math.round(grains * GRAIN_SHARE))
    ).map<Grain>(({ at, x }) => ({
      at: delay + at,
      gain: gain * (0.45 + Math.random() * 0.55),
      pan: panAt(x),
      rate: 1 + rise * (at / ms - 0.5),
    })),
    air: {
      at: delay,
      ms,
      gain,
      shape: crowd.map((value) => Math.sqrt(value / top)),
      pan: smooth(path, 3),
    } satisfies Air,
  };
}

interface EnterSound {
  origin: Point;
  reach: number;
  area: DOMRect;
  delayAt: (progress: number) => number;
  frames: { rect: DOMRect; delay: number }[];
}

export function playEnterSound({
  origin,
  reach,
  area,
  delayAt,
  frames,
}: EnterSound) {
  const sparks: Spark[] = [];
  const seenArea = {
    left: area.left,
    right: area.right,
    top: Math.max(area.top, 0),
    bottom: Math.min(area.bottom, window.innerHeight),
  };
  eachDot(seenArea, (x, y) => {
    const isHidden = frames.some(
      ({ rect }) =>
        x > rect.left && x < rect.right && y > rect.top && y < rect.bottom
    );
    const distance = Math.hypot(x - origin.x, y - origin.y) - WAVE_FRONT;
    sparks.push({
      x,
      at: delayAt(Math.max(0, distance) / reach),
      weight: isHidden ? HIDDEN_DOT_WEIGHT : 1,
    });
  });
  const wave = sparkle(sparks, {
    ms: ENTER_MS,
    delay: 0,
    grains: ENTER_GRAINS,
    gain: 1,
    rise: 0.12,
  });
  const seen = frames.filter(({ rect }) => isOnScreen(rect));
  const share = shareOf(seen.length);
  playScore({
    grains: wave.grains,
    air: [
      wave.air,
      ...seen.map(({ rect, delay }) => ({
        at: delay,
        ms: SWELL_MS,
        gain: 0.4 * share,
        shape: SWELL_SHAPE,
        pan: [panAt(middleOf(rect))],
      })),
    ],
    hits: seen.map(({ rect, delay }) => ({
      voice: "enter",
      at: delay + SWELL_LANDS_AT,
      gain: 0.4 * share * Math.sqrt(sizeOf(rect)),
      pan: panAt(middleOf(rect)),
      rate: 1,
    })),
  });
}

export function playExitSound(frames: DOMRect[]) {
  playScore({
    air: [{ at: 0, ms: BAR_LEAVES_MS, gain: 0.8, shape: BAR_SPEED, pan: [0] }],
    hits: frames.some(isOnScreen)
      ? [{ voice: "exit", at: SETTLE_AT, gain: 0.62, pan: 0, rate: 1 }]
      : [],
  });
}

export function playPickSound(rect: DOMRect, isResize: boolean) {
  const pan = panAt(middleOf(rect));
  playScore({
    air: isResize
      ? []
      : [{ at: 0, ms: PICK_MS, gain: 0.75, shape: SLAB_SPEED, pan: [pan] }],
    hits: [
      {
        voice: isResize ? "step" : "pick",
        at: 0,
        gain: isResize ? 0.24 : 0.4,
        pan,
        rate: 1.05 - 0.05 * sizeOf(rect),
      },
    ],
  });
}

export interface ShiftMove {
  rect: DOMRect;
  dx: number;
  dy: number;
}

export function playShiftSound(moves: ShiftMove[]) {
  if (!moves.length) return;
  const share = shareOf(moves.length);
  const grains = Math.max(2, Math.round(7 * share * GRAIN_SHARE));
  playScore({
    air: moves.map(({ rect, dx, dy }) => {
      const distance = clamp(Math.hypot(dx, dy) / 500, 0.5, 1.2);
      const size = Math.sqrt(clamp(sizeOf(rect), 0.5, 1.3));
      return {
        at: 0,
        ms: SHIFT_MS,
        gain: 1.15 * share * distance * size,
        shape: SLAB_SPEED,
        pan: samples(24, (time) =>
          panAt(middleOf(rect) - dx * (1 - SLAB_EASE(time)))
        ),
      };
    }),
    grains: moves.flatMap(({ rect }) =>
      Array.from({ length: grains }, () => {
        const at = SHIFT_MS * Math.random() ** 2.2;
        return {
          at,
          gain: 0.5 * share * (1 - at / 340),
          pan: panAt(rect.left + Math.random() * rect.width),
          rate: 1,
        };
      })
    ),
  });
}

export function playLandSound(
  landing: LandingSound,
  rect: DOMRect,
  delay: number,
  glideFrom?: number
) {
  const isDenied = landing === "deny";
  const x = middleOf(rect);
  const pan = panAt(x);
  const size = sizeOf(rect);
  const dust = isDenied ? 5 : 8 + Math.round(rect.width / 60);
  const air: Air[] = [
    {
      at: delay,
      ms: LAND_AIR_MS,
      gain: isDenied ? 0.35 : 0.7,
      shape: LAND_SHAPE,
      pan: [pan],
    },
  ];
  if (glideFrom !== undefined) {
    air.push({
      at: 0,
      ms: delay + 8,
      gain: isDenied ? 0.85 : 0.5,
      shape: GLIDE_SPEED,
      pan: samples(16, (time) =>
        panAt(glideFrom + (x - glideFrom) * GLIDE_EASE(time))
      ),
    });
  }
  playScore({
    air,
    grains: Array.from(
      { length: Math.max(3, Math.round(dust * GRAIN_SHARE)) },
      () => {
        const at = 25 + DUST_MS * Math.random() ** 1.7;
        const side = Math.random() * 2 - 1;
        return {
          at: delay + at,
          gain: 0.6 * (1 - at / 480) * (isDenied ? 0.5 : 1),
          pan: panAt(x + side * (rect.width / 2 + at * 0.06)),
          rate: 0.95,
        };
      }
    ),
    hits: [
      {
        voice: LANDING_VOICES[landing],
        at: delay,
        gain:
          (isDenied || landing === "add" ? 0.68 : 0.85) * (0.85 + 0.15 * size),
        pan,
        rate: 1.05 - 0.05 * size,
      },
    ],
  });
}

const flightEase = (time: number) =>
  time < 0.5 ? 4 * time ** 3 : 1 - (-2 * time + 2) ** 3 / 2;

export function playFlightSound(
  from: DOMRect,
  to: DOMRect,
  duration: number,
  landsAt: number
): StopSound {
  const start = { x: middleOf(from), y: from.top + from.height / 2 };
  const end = { x: middleOf(to), y: to.top + to.height / 2 };
  const pointAt = (share: number): Point => {
    const time = share * landsAt;
    return {
      x: start.x + (end.x - start.x) * flightEase(time),
      y:
        start.y +
        (end.y - start.y) * flightEase(time) -
        FLIGHT_ARC * Math.sin(Math.PI * time),
    };
  };
  const points = samples(49, (share) => share).map(pointAt);
  const speeds = points
    .slice(1)
    .map(({ x, y }, i) => Math.hypot(x - points[i].x, y - points[i].y));
  const top = Math.max(...speeds) || 1;
  return playScore({
    air: [
      {
        at: 0,
        ms: duration * landsAt,
        gain: 2,
        shape: speeds.map((speed) => Math.sqrt(speed / top)),
        pan: samples(24, (share) => panAt(pointAt(share).x)),
      },
    ],
  });
}

interface BreakUpSound {
  id: string;
  rect: DOMRect;
  isLeaving: boolean;
  joinedAt: number;
  delay: number;
  duration: number;
}

const breaking = new Map<string, StopSound>();

export function playBreakUpSound({
  id,
  rect,
  isLeaving,
  joinedAt,
  delay,
  duration,
}: BreakUpSound) {
  breaking.get(id)?.();
  breaking.delete(id);
  const bin = { x: rect.right - BIN_RIGHT, y: rect.top + BIN_TOP };
  const reach = Math.hypot(rect.width - BIN_RIGHT, rect.height - BIN_TOP) || 1;
  const sparks: Spark[] = [];
  eachDot(rect, (x, y) => {
    if (y < 0 || y > window.innerHeight) return;
    const far = Math.min(1, Math.hypot(x - bin.x, y - bin.y) / reach);
    const broken = (far + PEAK_CUT * CUT_BAND) / (1 + CUT_BAND);
    const moment = isLeaving ? broken : GROWN_AT * (1 - broken);
    if (moment <= joinedAt) return;
    sparks.push({ at: (moment - joinedAt) * duration, x, weight: 1 });
  });
  if (!sparks.length) return;

  const size = sizeOf(rect);
  const span = (1 - joinedAt) * duration;
  const { grains, air } = sparkle(sparks, {
    ms: span,
    delay,
    grains: 34 + 34 * Math.min(1.5, size),
    gain: 0.75 + 0.3 * Math.min(1.2, size),
    rise: isLeaving ? 0.3 : -0.3,
  });
  const pan = panAt(middleOf(rect));
  const hits: Hit[] = [];
  if (!isLeaving) {
    const at = delay + span * 0.93;
    hits.push({ voice: "restore", at, gain: 0.55, pan, rate: 1 });
  } else if (!joinedAt) {
    hits.push({ voice: "remove", at: delay, gain: 0.52, pan, rate: 1 });
  }
  const score: Score = { grains, air: [air], hits };
  const stop = playScore(score);
  breaking.set(id, stop);
  window.setTimeout(() => {
    if (breaking.get(id) === stop) breaking.delete(id);
  }, delay + span);
}

export function playResizeSound(rect: DOMRect) {
  const pan = panAt(middleOf(rect));
  playScore({
    air: [{ at: 0, ms: RESIZE_MS, gain: 1, shape: SLAB_SPEED, pan: [pan] }],
    hits: [{ voice: "step", at: 0, gain: 0.36, pan, rate: 1 }],
  });
}

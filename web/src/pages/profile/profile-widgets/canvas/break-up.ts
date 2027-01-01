import { prefersReducedMotion, widgetEl } from "./drop-motion";
import { DOT_STEP, type DotField } from "./dot-field";
import { playBreakUpSound } from "./edit-sounds";
import { endSwell, REST_PX, smootherStep } from "./edit-wave";

const LEAVE_MS = 780;
const RETURN_MS = 820;
/** The part of the return in which the dots grow. The widget settles after. */
const GROWN_AT = 0.85;

/** The width of the cut that crosses the widget, as a part of its reach. */
const CUT_BAND = 0.5;
/** Dots of this radius cover their whole cell, corners included. */
const FULL_RADIUS = 13.2;
const MIN_RADIUS = 0.4;
/** The middle of the bin, from the top right corner of the widget. */
const BIN_RIGHT = 24;
const BIN_TOP = 25;
/** Room around the widget for its slab and its shadow. */
const SHADOW_ROOM = 26;
const EMPTY_PATH = 'path("M0 0")';

const SINK_SHARE = 0.35;
const CREST_PX = 6;
const JOIN_MS = 200;

const LANDING_GLOW = 0.7;

const RIPPLE_MS = 460;
const RIPPLE_STEPS = 16;
const RIPPLE_REACH = 1400;
/** How fast the ripple dies out. */
const RIPPLE_DECAY = 1.5;
const RIPPLE_PX_PER_MS = 4.5;
const LEAVE_RIPPLE = { at: 0.2, height: 1.4 };
const RETURN_RIPPLE = { at: 0.5, height: 2 };
const HELD = ".widget-frame--lift, .widget-frame--sizing";

interface Run {
  id: string;
  el: HTMLElement;
  isLeaving: boolean;
  startedAt: number;
  /** The moment of the motion, 0 to 1, at which this run joined it. */
  joinedAt: number;
  liftFrom: number;
  /** How far the widget is broken up, 0 to 1. */
  broken: number;
  hasRippled: boolean;
  onGone?: () => void;
}

const clamp01 = (value: number) => Math.min(1, Math.max(0, value));
const hump = (t: number) => Math.sin(Math.PI * clamp01(t)) ** 2;

const liftOf = (el: HTMLElement) =>
  -(Number.parseFloat(getComputedStyle(el).translate.split(" ")[1]) || 0);

/** How far the dot at this place of the widget is cut, 0 to 1. */
const cutAt = (rect: DOMRect, x: number, y: number, broken: number) => {
  const binX = rect.width - BIN_RIGHT;
  const reach = Math.hypot(binX, rect.height - BIN_TOP) || 1;
  const distance = Math.min(1, Math.hypot(x - binX, y - BIN_TOP) / reach);
  return clamp01((broken * (1 + CUT_BAND) - distance) / CUT_BAND);
};

/** The first dot of the lattice at or after `from`. */
const firstDot = (from: number, origin: number) =>
  origin + Math.ceil((from - origin) / DOT_STEP) * DOT_STEP;

/** The widget cut into dots that lie on the dots of the page. */
function cutPath(
  rect: DOMRect,
  broken: number,
  origin: { x: number; y: number }
) {
  const half = DOT_STEP / 2;
  const right = Math.min(rect.right + SHADOW_ROOM, window.innerWidth) + half;
  const bottom = Math.min(rect.bottom + SHADOW_ROOM, window.innerHeight) + half;
  const firstX = firstDot(
    Math.max(rect.left - SHADOW_ROOM, 0) - half,
    origin.x
  );
  const firstY = firstDot(Math.max(rect.top - SHADOW_ROOM, 0) - half, origin.y);
  let path = "";

  for (let pageY = firstY; pageY <= bottom; pageY += DOT_STEP) {
    const y = pageY - rect.top;
    // Whole dots next to each other become one box, which keeps the path short.
    let boxFrom: number | null = null;
    const closeBox = (to: number) => {
      if (boxFrom === null) return;
      const width = to - boxFrom;
      path += `M${boxFrom.toFixed(1)} ${(y - half).toFixed(1)}h${width.toFixed(1)}v${DOT_STEP}h${(-width).toFixed(1)}z`;
      boxFrom = null;
    };
    let x = firstX - rect.left;
    for (; x + rect.left <= right; x += DOT_STEP) {
      const cut = cutAt(rect, x, y, broken);
      if (cut <= 0) {
        boxFrom ??= x - half;
        continue;
      }
      closeBox(x - half);
      const radius = FULL_RADIUS * (1 - smootherStep(cut));
      if (radius < MIN_RADIUS) continue;
      const r = radius.toFixed(2);
      const d = (2 * radius).toFixed(2);
      path += `M${(x - radius).toFixed(1)} ${y.toFixed(1)}a${r} ${r} 0 1 1 ${d} 0a${r} ${r} 0 1 1 -${d} 0`;
    }
    closeBox(x - half);
  }
  return path ? `path("${path}")` : EMPTY_PATH;
}

const clearLook = (el: HTMLElement) => {
  for (const name of ["clip-path", "translate", "box-shadow", "transition"]) {
    el.style.removeProperty(name);
  }
};

/** Breaks removed widgets into the dots of the page, and puts them back. */
export function createBreakUp(
  grid: HTMLElement,
  getField: () => DotField | null
) {
  const runs = new Map<string, Run>();
  let raf = 0;

  const momentOf = (run: Run, now: number) =>
    Math.min(
      1,
      run.joinedAt +
        Math.max(0, now - run.startedAt) /
          (run.isLeaving ? LEAVE_MS : RETURN_MS)
    );

  const liftAt = (run: Run, moment: number, now: number) => {
    const since = moment - run.joinedAt;
    if (run.isLeaving) {
      return run.liftFrom * (1 - smootherStep(since / SINK_SHARE));
    }
    const settled = smootherStep(since / (1 - run.joinedAt || 1));
    const joined = clamp01((now - run.startedAt) / JOIN_MS);
    const crest = hump((moment - SINK_SHARE) / (1 - SINK_SHARE));
    return (
      run.liftFrom +
      (REST_PX - run.liftFrom) * settled +
      CREST_PX * crest * (run.joinedAt > 0 ? joined : 1)
    );
  };

  const paint = (run: Run, now: number) => {
    const { el } = run;
    const moment = momentOf(run, now);
    run.broken = run.isLeaving ? moment : 1 - clamp01(moment / GROWN_AT);
    const lift = liftAt(run, moment, now).toFixed(2);
    el.style.transition = "none";
    el.style.translate = `0 -${lift}px`;
    el.style.boxShadow = `0 0 0 1px var(--ol), 0 ${lift}px 0 1px var(--ol), 0 12px 18px -8px rgba(0, 0, 0, 0.6)`;
    if (run.broken <= 0) {
      el.style.removeProperty("clip-path");
      return moment;
    }
    if (run.broken >= 1) {
      el.style.clipPath = EMPTY_PATH;
      return moment;
    }
    const rect = el.getBoundingClientRect();
    const place = getField()?.place();
    const origin = place
      ? { x: place.left + place.x0, y: place.top + place.y0 }
      : { x: rect.left, y: rect.top };
    el.style.clipPath = cutPath(rect, run.broken, origin);
    return moment;
  };

  const ripple = (run: Run, height: number) => {
    const from = run.el.getBoundingClientRect();
    const x = from.left + from.width / 2;
    const y = from.top + from.height / 2;
    for (const el of grid.querySelectorAll<HTMLElement>("article[data-wid]")) {
      if (runs.has(el.dataset.wid ?? "") || el.matches(HELD)) continue;
      const rect = el.getBoundingClientRect();
      const distance = Math.hypot(
        rect.left + rect.width / 2 - x,
        rect.top + rect.height / 2 - y
      );
      if (distance > RIPPLE_REACH) continue;
      const strength = height * (1 - distance / RIPPLE_REACH);
      el.animate(
        Array.from({ length: RIPPLE_STEPS + 1 }, (_, step) => {
          const t = step / RIPPLE_STEPS;
          const lift =
            strength *
            Math.sin(2 * Math.PI * t) *
            Math.pow(1 - t, RIPPLE_DECAY);
          return { transform: `translateY(${(-lift).toFixed(2)}px)` };
        }),
        { duration: RIPPLE_MS, delay: distance / RIPPLE_PX_PER_MS }
      );
    }
  };

  const light = () => {
    const field = getField();
    if (!field) return;
    if (!runs.size) {
      field.light(null);
      return;
    }
    const { left, top } = field.place();
    const cuts = [...runs.values()].map(({ el, broken }) => ({
      rect: el.getBoundingClientRect(),
      broken,
    }));
    field.light((dotX, dotY) => {
      const x = dotX + left;
      const y = dotY + top;
      let glow = 0;
      for (const { rect, broken } of cuts) {
        if (x < rect.left || x > rect.right) continue;
        if (y < rect.top || y > rect.bottom) continue;
        const cut = cutAt(rect, x - rect.left, y - rect.top, broken);
        glow = LANDING_GLOW * Math.sin(Math.PI * clamp01((cut - 0.5) / 0.5));
      }
      return glow;
    });
  };

  const step = (now: number) => {
    raf = 0;
    for (const run of [...runs.values()]) {
      const moment = paint(run, now);
      const { at, height } = run.isLeaving ? LEAVE_RIPPLE : RETURN_RIPPLE;
      if (!run.hasRippled && moment >= at) {
        run.hasRippled = true;
        ripple(run, height);
      }
      if (moment < 1) continue;
      runs.delete(run.id);
      // A widget that left stays cut away until React removes it.
      if (run.isLeaving) run.onGone?.();
      else clearLook(run.el);
    }
    light();
    if (runs.size) raf = requestAnimationFrame(step);
  };

  const start = (
    id: string,
    isLeaving: boolean,
    delay: number,
    onGone?: () => void
  ) => {
    const el = widgetEl(grid, id);
    if (!el || prefersReducedMotion()) {
      if (el) clearLook(el);
      runs.delete(id);
      onGone?.();
      return;
    }
    const current = runs.get(id);
    const broken = current?.broken ?? (isLeaving ? 0 : 1);
    const isTurning = current !== undefined;
    const run: Run = {
      id,
      el,
      isLeaving,
      startedAt: performance.now() + (isTurning ? 0 : delay),
      joinedAt: isLeaving ? broken : (1 - broken) * GROWN_AT,
      liftFrom: isLeaving || isTurning ? liftOf(el) : 0,
      broken,
      hasRippled: isTurning,
      onGone,
    };
    endSwell(grid, id);
    runs.set(id, run);
    playBreakUpSound({
      id,
      rect: el.getBoundingClientRect(),
      isLeaving,
      joinedAt: run.joinedAt,
      delay: isTurning ? 0 : delay,
      duration: isLeaving ? LEAVE_MS : RETURN_MS,
    });
    paint(run, performance.now());
    if (!raf) raf = requestAnimationFrame(step);
  };

  return {
    leave: (id: string, delay: number, onGone: () => void) =>
      start(id, true, delay, onGone),
    comeBack: (id: string, delay: number) => start(id, false, delay),
    dispose: () => {
      cancelAnimationFrame(raf);
      raf = 0;
      for (const { el } of runs.values()) clearLook(el);
      runs.clear();
      getField()?.light(null);
    },
  };
}

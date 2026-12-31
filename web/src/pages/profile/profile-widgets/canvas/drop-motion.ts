import {
  playLandSound,
  playResizeSound,
  type LandingSound,
} from "./edit-sounds";

export interface PendingFlip {
  id: string;
  from: DOMRect | null;
  landing?: LandingSound;
  lean?: { angle: number; x: number; y: number };
}

const THUD_RADIUS = 1400;
const THUD_DURATION = 340;
const THUD_DELAY_DIVISOR = 4.5;
const SLAM_DURATION = 130;
const LEAN_DURATION = 240;
const LEAN_EASE = "cubic-bezier(.22,1,.36,1)";
const MIN_LEAN = 0.05;
const GLIDE_THUD_DELAY = 195;
const SLAM_THUD_DELAY = 130;
const GLIDE_CLEANUP_MS = 320;
const DUST_MAX = 26;
const DUST_LIFETIME_MS = 1200;
const DUST_BASE_COUNT = 10;
const DUST_PX_PER_PARTICLE = 40;
const DUST_SIDE_PARTICLES = 6;
const DUST_MIN_SIZE = 10;
const DUST_SIZE_RANGE = 14;
const DUST_MIN_DURATION = 480;
const DUST_DURATION_RANGE = 360;
const DUST_EASE = "cubic-bezier(.15,.7,.3,1)";
const SLAM_SCALE = "scale(1.03)";
const THUD_MIN_STRENGTH = 0.25;
const THUD_LIFT_PX = 3.2;
const THUD_SWAY_PX = 0.9;
const GLIDE_DURATION = ".2s";
const LOCK_EASE = "cubic-bezier(.55,0,.85,.45)";
const SETTLE =
  "translate .3s cubic-bezier(.22,1,.36,1), box-shadow .3s cubic-bezier(.22,1,.36,1), border-color .15s ease";

const FRAME_CONTROLS =
  ".widget-frame__bar, .widget-frame__bad, .widget-frame__size, .widget-frame__resize";
const HELD = ".widget-frame--lift, .widget-frame--sizing";
const RESIZE_ID = "widget-resize";
const SHIFT_ID = "widget-shift";
const RESIZE_DURATION = 320;
const RESIZE_EASE = "cubic-bezier(.22,1,.36,1)";

export const prefersReducedMotion = () =>
  typeof window.matchMedia === "function" &&
  window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export const widgetEl = (grid: HTMLElement, id: string) =>
  grid.querySelector<HTMLElement>(`[data-wid="${CSS.escape(id)}"]`);

export function slam(el: HTMLElement) {
  if (prefersReducedMotion() || !el.animate) return;
  el.animate([{ transform: SLAM_SCALE }, { transform: "none" }], {
    duration: SLAM_DURATION,
    easing: LOCK_EASE,
  });
}

export function dust(grid: HTMLElement, el: HTMLElement) {
  const x0 = el.offsetLeft;
  const y0 = el.offsetTop;
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  const n = Math.min(
    DUST_MAX,
    DUST_BASE_COUNT + Math.round(w / DUST_PX_PER_PARTICLE)
  );
  for (let i = 0; i < n; i++) {
    const p = document.createElement("i");
    p.className = "widget-canvas__dust";
    const side = i < n - DUST_SIDE_PARTICLES ? "b" : i % 2 ? "l" : "r";
    const s = DUST_MIN_SIZE + Math.random() * DUST_SIZE_RANGE;
    let x: number;
    let y: number;
    let dx: number;
    let dy: number;
    if (side === "b") {
      x = x0 + Math.random() * w;
      y = y0 + h + 1 + Math.random() * 3;
      dx = ((x - (x0 + w / 2)) / (w / 2)) * (14 + Math.random() * 26);
      dy = Math.random() * 8 - 3;
    } else {
      x = side === "l" ? x0 - 2 : x0 + w + 2;
      y = y0 + h - Math.random() * Math.min(48, h * 0.35);
      dx = (side === "l" ? -1 : 1) * (12 + Math.random() * 22);
      dy = -(Math.random() * 10);
    }
    p.style.cssText = `left: ${x - s / 2}px; top: ${y - s / 2}px; width: ${s}px; height: ${s}px`;
    grid.appendChild(p);
    const animation = p.animate(
      [
        { transform: "translate(0, 0) scale(.5)", opacity: 0.9 },
        {
          transform: `translate(${dx}px, ${dy}px) scale(${1.4 + Math.random()})`,
          opacity: 0,
        },
      ],
      {
        duration: DUST_MIN_DURATION + Math.random() * DUST_DURATION_RANGE,
        easing: DUST_EASE,
      }
    );
    animation.onfinish = () => p.remove();
    window.setTimeout(() => p.remove(), DUST_LIFETIME_MS);
  }
}

export function thud(
  grid: HTMLElement,
  id: string,
  delay: number,
  landing: LandingSound = "drop",
  glideFrom?: number
) {
  if (prefersReducedMotion() || !grid.animate) return;
  const slot = widgetEl(grid, id);
  if (slot) {
    const { left, top } = grid.getBoundingClientRect();
    const rect = new DOMRect(
      left + slot.offsetLeft,
      top + slot.offsetTop,
      slot.offsetWidth,
      slot.offsetHeight
    );
    playLandSound(landing, rect, delay, glideFrom);
  }
  window.setTimeout(() => {
    const me = widgetEl(grid, id);
    if (!me?.animate) return;
    const r = me.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    dust(grid, me);
    grid.querySelectorAll<HTMLElement>("article[data-wid]").forEach((el) => {
      if (el === me || !el.animate || el.matches(HELD)) return;
      const b = el.getBoundingClientRect();
      const bx = b.left + b.width / 2;
      const d = Math.hypot(bx - cx, b.top + b.height / 2 - cy);
      if (d > THUD_RADIUS) return;
      const k = Math.max(THUD_MIN_STRENGTH, 1 - d / THUD_RADIUS);
      const y = THUD_LIFT_PX * k;
      const x = (bx < cx ? -1 : 1) * THUD_SWAY_PX * k;
      el.animate(
        [
          { transform: "none" },
          { transform: `translate(${x}px, ${-y}px)`, offset: 0.3 },
          {
            transform: `translate(${-x * 0.5}px, ${y * 0.45}px)`,
            offset: 0.6,
          },
          {
            transform: `translate(${x * 0.2}px, ${-y * 0.15}px)`,
            offset: 0.82,
          },
          { transform: "none" },
        ],
        {
          duration: THUD_DURATION,
          delay: Math.round(d / THUD_DELAY_DIVISOR),
          easing: "ease-out",
        }
      );
    });
  }, delay);
}

function straighten(
  el: HTMLElement,
  lean: PendingFlip["lean"],
  dx: number,
  dy: number
) {
  if (!lean || Math.abs(lean.angle) < MIN_LEAN) return;
  const transformOrigin = `${lean.x + dx}px ${lean.y + dy}px`;
  const filter = "opacity(1)";
  el.animate(
    [
      { rotate: `${lean.angle}deg`, transformOrigin, filter },
      { rotate: "0deg", transformOrigin, filter },
    ],
    { duration: LEAN_DURATION, easing: LEAN_EASE }
  );
}

export function playDrop(grid: HTMLElement, flip: PendingFlip) {
  const el = widgetEl(grid, flip.id);
  if (!el) return;
  if (flip.from && !prefersReducedMotion()) {
    const to = el.getBoundingClientRect();
    const fx = flip.from.left - to.left;
    const fy = flip.from.top - to.top;
    straighten(el, flip.lean, fx, fy);
    if (Math.abs(fx) + Math.abs(fy) > 1) {
      el.style.transition = SETTLE;
      el.style.transform = `translate(${fx}px, ${fy}px) ${SLAM_SCALE}`;
      void el.offsetWidth;
      el.style.transition = `transform ${GLIDE_DURATION} ${LOCK_EASE}, ${SETTLE}`;
      el.style.transform = "";
      window.setTimeout(() => {
        el.style.transition = "";
      }, GLIDE_CLEANUP_MS);
      thud(
        grid,
        flip.id,
        GLIDE_THUD_DELAY,
        flip.landing,
        flip.from.left + flip.from.width / 2
      );
      return;
    }
  }
  slam(el);
  thud(grid, flip.id, SLAM_THUD_DELAY, flip.landing);
}

export function playShift(el: HTMLElement, dx: number, dy: number) {
  if (!el.animate) return;
  const shown = el.getBoundingClientRect();
  for (const animation of el.getAnimations()) {
    if (animation.id === SHIFT_ID) animation.cancel();
  }
  const settled = el.getBoundingClientRect();
  const x = dx + shown.left - settled.left;
  const y = dy + shown.top - settled.top;
  el.animate([{ translate: `${x}px ${y}px` }, { translate: "0px 0px" }], {
    id: SHIFT_ID,
    duration: RESIZE_DURATION,
    easing: RESIZE_EASE,
    composite: "add",
  });
}

export const rectOf = (grid: HTMLElement, id: string) =>
  widgetEl(grid, id)?.getBoundingClientRect() ?? null;

function sizeOf(part: Element) {
  const { width, height } = getComputedStyle(part);
  return { width, height };
}

export function playResize(grid: HTMLElement, { id, from }: PendingFlip) {
  const el = widgetEl(grid, id);
  if (!el?.animate || !from || prefersReducedMotion()) return;
  const parts = [el, ...el.children];
  for (const part of parts) {
    for (const animation of part.getAnimations()) {
      if (animation.id === RESIZE_ID) animation.cancel();
    }
  }
  const to = el.getBoundingClientRect();
  const contents = [...el.children]
    .filter((part) => !part.matches(FRAME_CONTROLS))
    .map((part) => ({ part, ...sizeOf(part) }));
  if (
    Math.abs(from.width - to.width) < 1 &&
    Math.abs(from.height - to.height) < 1
  ) {
    return;
  }
  playResizeSound(to);
  const timing = {
    id: RESIZE_ID,
    duration: RESIZE_DURATION,
    easing: RESIZE_EASE,
  };
  el.animate(
    [
      {
        width: `${from.width}px`,
        height: `${from.height}px`,
        transform: `translate(${from.left - to.left}px, ${from.top - to.top}px)`,
      },
      {
        width: `${to.width}px`,
        height: `${to.height}px`,
        transform: "none",
      },
    ],
    timing
  );
  // The content switches to its new layout at once, so it fades in.
  for (const { part, width, height } of contents) {
    const still = {
      width,
      height,
      flexGrow: 0,
      flexShrink: 0,
      flexBasis: height,
    };
    part.animate(
      [
        { ...still, opacity: 0 },
        { ...still, opacity: 1 },
      ],
      timing
    );
  }
}

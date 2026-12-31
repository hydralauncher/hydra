import { prefersReducedMotion, widgetEl } from "./drop-motion";
import { playEnterSound, playExitSound } from "./edit-sounds";

/** How long the wave takes to cross the page, in seconds. */
export const WAVE_SECONDS = 0.75;
const WAVE_POWER = 1.3;

const TOGGLE_SELECTOR = "[data-widgets-toggle]";
const DOTS_SELECTOR = ".widget-canvas__dots";

const SWELL_ID = "widget-swell";
const SWELL_MS = 800;
const SWELL_STEPS = 36;
const SWELL_PX = 8;
/** Below 1, the crest comes earlier than the middle of the swell. */
const CREST_LEAN = 0.75;
const FADE_MS = 200;
const HOVER_MS = 300;
const SETTLE_MS = 220;
const EASE = "cubic-bezier(.22,1,.36,1)";

/** These must match the resting look of an edited widget in widget-frame.scss. */
export const REST_PX = 3;
const REST = `0 ${-REST_PX}px`;
const SLAB_COLOR = "#737478";
const FLAT: Keyframe = {
  boxShadow: "0 0 0 1px transparent, 0 0 0 1px transparent",
  borderColor: "transparent",
};
const SLAB: Keyframe = {
  boxShadow: `0 0 0 1px ${SLAB_COLOR}, 0 ${REST_PX}px 0 1px ${SLAB_COLOR}`,
  borderColor: SLAB_COLOR,
};

const RAISED = ":hover, :focus-visible, .widget-frame--selected";

interface Point {
  x: number;
  y: number;
}

export const smootherStep = (t: number) => {
  const x = Math.min(1, Math.max(0, t));
  return x * x * x * (x * (x * 6 - 15) + 10);
};

const middleOf = (rect: DOMRect): Point => ({
  x: rect.left + rect.width / 2,
  y: rect.top + rect.height / 2,
});

/** The middle of the button that opened the editor, or of the area. */
export const waveOrigin = (area: DOMRect): Point => {
  for (const button of document.querySelectorAll(TOGGLE_SELECTOR)) {
    const rect = button.getBoundingClientRect();
    if (rect.width > 0) return middleOf(rect);
  }
  return middleOf(area);
};

/** The distance from the origin to the farthest corner of the area. */
export const waveReach = (origin: Point, area: DOMRect) =>
  Math.hypot(
    Math.max(origin.x - area.left, area.right - origin.x),
    Math.max(origin.y - area.top, area.bottom - origin.y)
  ) || 1;

/** The part of the reach that the wave covers after `seconds`, 0 to 1. */
export const waveProgress = (seconds: number) =>
  1 - Math.pow(1 - Math.min(1, seconds / WAVE_SECONDS), WAVE_POWER);

const waveDelayMs = (progress: number) =>
  1000 *
  WAVE_SECONDS *
  (1 - Math.pow(1 - Math.min(1, progress), 1 / WAVE_POWER));

// One curve from the ground, over the crest and down to the resting lift.
const SWELL: Keyframe[] = Array.from({ length: SWELL_STEPS + 1 }, (_, step) => {
  const t = step / SWELL_STEPS;
  const crest = Math.sin(Math.PI * Math.pow(t, CREST_LEAN)) ** 2;
  const lift = REST_PX * smootherStep(t) + SWELL_PX * crest;
  return { translate: `0 ${(-lift).toFixed(2)}px` };
});

const framesOf = (grid: HTMLElement) =>
  grid.querySelectorAll<HTMLElement>("article[data-wid]");

const holdOf = (frame: HTMLElement) => {
  const hold = frame.previousElementSibling;
  return hold?.matches(".widget-frame__hold") ? hold : null;
};

export const isSwell = (animation: Animation) => animation.id === SWELL_ID;

const cancelSwell = (frame: HTMLElement) => {
  for (const el of [frame, holdOf(frame)]) {
    for (const animation of el?.getAnimations?.() ?? []) {
      if (isSwell(animation)) animation.cancel();
    }
  }
};

/** Stops the swell of one widget, so that a drag can move it. */
export function endSwell(grid: HTMLElement, id: string) {
  const frame = widgetEl(grid, id);
  if (frame) cancelSwell(frame);
}

/** Lifts every widget as the wave of dots passes under it. */
export function playSwell(grid: HTMLElement) {
  if (prefersReducedMotion() || !grid.animate) return;
  const dots = document.querySelector(DOTS_SELECTOR);
  const area = (dots ?? document.documentElement).getBoundingClientRect();
  const origin = waveOrigin(area);
  const reach = waveReach(origin, area);
  const plans = [...framesOf(grid)].map((frame) => {
    const { x, y } = middleOf(frame.getBoundingClientRect());
    const distance = Math.hypot(x - origin.x, y - origin.y);
    return { frame, delay: waveDelayMs(distance / reach) };
  });
  playEnterSound({
    origin,
    reach,
    area,
    delayAt: waveDelayMs,
    frames: plans.map(({ frame, delay }) => ({
      rect: frame.getBoundingClientRect(),
      delay,
    })),
  });

  for (const { frame, delay } of plans) {
    cancelSwell(frame);
    const timing = { id: SWELL_ID, delay, fill: "backwards" as const };
    const swell = frame.animate(SWELL, { ...timing, duration: SWELL_MS });
    // The soft shadow stays on the hold until the swell ends. On the frame it
    // would darken the slab below.
    const slab = frame.animate([FLAT, SLAB], {
      ...timing,
      fill: "both",
      duration: FADE_MS,
      easing: "ease-out",
    });
    swell.onfinish = () => {
      slab.cancel();
      if (!frame.matches(RAISED)) return;
      // This widget rests higher than the others, so it glides there.
      frame.animate([{ translate: REST, ...SLAB }, {}], {
        id: SWELL_ID,
        duration: HOVER_MS,
        easing: EASE,
      });
    };
    // The hold stays on the ground and fills the gap under the widget.
    holdOf(frame)?.animate(
      [
        { opacity: 0 },
        { opacity: 1, offset: FADE_MS / SWELL_MS },
        { opacity: 1 },
      ],
      { ...timing, duration: SWELL_MS }
    );
  }
}

/** Puts every widget back on the ground when editing ends. */
export function playSettle(grid: HTMLElement) {
  if (prefersReducedMotion() || !grid.animate) return;
  if (grid.isConnected) {
    playExitSound(
      [...framesOf(grid)].map((frame) => frame.getBoundingClientRect())
    );
  }
  for (const frame of framesOf(grid)) {
    const isSwelling = frame.getAnimations().some(isSwell);
    const translate = isSwelling ? getComputedStyle(frame).translate : REST;
    cancelSwell(frame);
    frame.animate([{ translate }, {}], {
      id: SWELL_ID,
      duration: SETTLE_MS,
      easing: "ease-out",
    });
  }
}

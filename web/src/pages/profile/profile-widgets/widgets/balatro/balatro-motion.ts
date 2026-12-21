interface Motion {
  x: number;
  y: number;
  tx: number;
  ty: number;
  h: number;
  th: number;
  juice: { t0: number; amount: number; rotation: number } | null;
}

const MS_PER_SECOND = 1000;
const JUICE_SECONDS = 0.4;
const JUICE_SCALE_FREQUENCY = 50.8;
const JUICE_ROTATION_FREQUENCY = 40.8;
const JUICE_SETTLE = 0.6;
const FOLLOW_RATE = 0.2;
const SETTLE_EPSILON = 0.002;
const PERSPECTIVE_PX = 520;
const HOVER_LIFT_PX = 8;
const TILT_DEGREES = 26;
const HOVER_GROWTH = 0.04;
const RADIANS_TO_DEGREES = 180 / Math.PI;
const SWAY_PERIOD_SECONDS = 3.6;
const CARD_JUICE = { amount: 0.07, rotation: 0.03 };
const ROW_JUICE = { amount: 0.05, rotation: 0.015 };
const TIP_MARGIN_PX = 4;
const TIP_GAP_PX = 8;

const live = new Map<HTMLElement, Motion>();
let frameId = 0;

export const prefersReducedMotion = () =>
  typeof window !== "undefined" &&
  window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const motionOf = (el: HTMLElement): Motion => {
  let state = live.get(el);
  if (!state) {
    state = { x: 0.5, y: 0.5, tx: 0.5, ty: 0.5, h: 0, th: 0, juice: null };
    live.set(el, state);
  }
  return state;
};

function frame(now: number) {
  frameId = 0;
  let more = false;
  live.forEach((state, el) => {
    if (!el.isConnected) {
      live.delete(el);
      return;
    }
    let scale = 1;
    let rotation = 0;
    if (state.juice) {
      const t = (now - state.juice.t0) / MS_PER_SECOND;
      const p = Math.max(0, 1 - t / JUICE_SECONDS);
      if (p <= 0) {
        state.juice = null;
      } else {
        const { amount } = state.juice;
        scale =
          1 +
          amount * Math.sin(JUICE_SCALE_FREQUENCY * t) * p ** 3 -
          JUICE_SETTLE * amount * p ** 4;
        rotation =
          state.juice.rotation *
          Math.sin(JUICE_ROTATION_FREQUENCY * t) *
          p ** 2;
        more = true;
      }
    }
    state.x += (state.tx - state.x) * FOLLOW_RATE;
    state.y += (state.ty - state.y) * FOLLOW_RATE;
    state.h += (state.th - state.h) * FOLLOW_RATE;
    if (
      Math.abs(state.tx - state.x) +
        Math.abs(state.ty - state.y) +
        Math.abs(state.th - state.h) >
      SETTLE_EPSILON
    ) {
      more = true;
    }
    const tilt = el.classList.contains("bal-cw") ? state.h : 0;
    const lift = -HOVER_LIFT_PX * tilt;
    const tiltX = -(state.y - 0.5) * TILT_DEGREES * tilt;
    const tiltY = (state.x - 0.5) * TILT_DEGREES * tilt;
    const spin = rotation * RADIANS_TO_DEGREES;
    const grow = scale + HOVER_GROWTH * tilt;
    el.style.transform = `perspective(${PERSPECTIVE_PX}px) translateY(${lift.toFixed(2)}px) rotateX(${tiltX.toFixed(2)}deg) rotateY(${tiltY.toFixed(2)}deg) rotate(${spin.toFixed(2)}deg) scale(${grow.toFixed(4)})`;
    if (!state.juice && state.h < SETTLE_EPSILON && state.th === 0) {
      el.style.transform = "";
      live.delete(el);
    }
  });
  if (more || live.size) tick();
}

function tick() {
  if (!frameId && !prefersReducedMotion()) {
    frameId = requestAnimationFrame(frame);
  }
}

export function juice(el: HTMLElement, amount: number, rotation: number) {
  if (prefersReducedMotion()) return;
  const state = motionOf(el);
  state.juice = {
    t0: performance.now(),
    amount,
    rotation: (Math.random() < 0.5 ? -1 : 1) * rotation,
  };
  tick();
}

function hookCard(el: HTMLElement) {
  if (el.dataset.balHooked) return;
  el.dataset.balHooked = "1";
  el.classList.add("bal-sway");
  el.style.animationDelay = `${-(Math.random() * SWAY_PERIOD_SECONDS).toFixed(2)}s`;
  const host = el.closest<HTMLElement>(".bal-tw") ?? el;
  host.addEventListener("pointerenter", () => {
    juice(el, CARD_JUICE.amount, CARD_JUICE.rotation);
    motionOf(el).th = 1;
  });
  host.addEventListener("pointermove", (event) => {
    const state = live.get(el);
    if (!state) return;
    const box = host.getBoundingClientRect();
    state.tx = (event.clientX - box.left) / box.width;
    state.ty = (event.clientY - box.top) / box.height;
    tick();
  });
  host.addEventListener("pointerleave", () => {
    const state = live.get(el);
    if (!state) return;
    state.th = 0;
    state.tx = 0.5;
    state.ty = 0.5;
    tick();
  });
  host.addEventListener("focus", () =>
    juice(el, CARD_JUICE.amount, CARD_JUICE.rotation)
  );
}

function hookRow(el: HTMLElement) {
  if (el.dataset.balHooked) return;
  el.dataset.balHooked = "1";
  el.addEventListener("pointerenter", () =>
    juice(el, ROW_JUICE.amount, ROW_JUICE.rotation)
  );
}

export function decorate(root: HTMLElement) {
  root.querySelectorAll<HTMLElement>(".bal-cw").forEach(hookCard);
  root.querySelectorAll<HTMLElement>(".bal-hd").forEach(hookRow);
}

export function clampTip(host: HTMLElement, bound: DOMRect) {
  const tip = host.querySelector<HTMLElement>(":scope > .bal-tp");
  if (!tip) return;
  const { animation, transition } = tip.style;
  tip.style.animation = "none";
  tip.style.transition = "none";
  tip.style.marginLeft = "0px";
  tip.style.top = "";
  tip.style.bottom = "";
  const k = tip.getBoundingClientRect().width / (tip.offsetWidth || 1) || 1;
  const margin = TIP_MARGIN_PX;
  let rect = tip.getBoundingClientRect();
  if (rect.top < bound.top + margin) {
    const hostRect = host.getBoundingClientRect();
    if (hostRect.bottom + rect.height + TIP_GAP_PX * k < bound.bottom) {
      tip.style.bottom = "auto";
      tip.style.top = `calc(100% + ${TIP_GAP_PX}px)`;
      rect = tip.getBoundingClientRect();
    }
  }
  if (rect.top < bound.top + margin || rect.bottom > bound.bottom - margin) {
    const dy =
      rect.top < bound.top + margin
        ? bound.top + margin - rect.top
        : bound.bottom - margin - rect.bottom;
    tip.style.bottom = "auto";
    tip.style.top = `${tip.offsetTop + dy / k}px`;
    rect = tip.getBoundingClientRect();
  }
  let dx = 0;
  if (rect.width > bound.width - 2 * margin)
    dx = bound.left + margin - rect.left;
  else if (rect.left < bound.left + margin)
    dx = bound.left + margin - rect.left;
  else if (rect.right > bound.right - margin) {
    dx = bound.right - margin - rect.right;
  }
  tip.style.marginLeft = `${dx / k}px`;
  tip.getBoundingClientRect();
  tip.style.animation = animation;
  tip.style.transition = transition;
}

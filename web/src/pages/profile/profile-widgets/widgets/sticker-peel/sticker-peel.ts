import { PEEL, peelRenderer, type Light } from "./peel-renderer";
import {
  loadPeelSource,
  readyPeelSource,
  type PeelSource,
  type StickerEdge,
} from "./peel-source";

const CANVAS_SCALE = 1.16;
const CANVAS_MARGIN = 36;
const MAX_PIXEL_RATIO = 2;
const HOVER_FREQUENCY = 3;
const REST_FREQUENCY = 3.6;
const HOVER_DAMPING = 0.7;
const REST_DAMPING = 0.62;
const MAX_STEP = 1 / 30;
const MIN_STEP = 0.001;
const FIRST_STEP = 1 / 60;
const LIGHT_SMOOTHING = 0.08;
const REST_LIGHT_X = 0.45;
const REST_LIGHT_Y = 0.9;
const REST_LIGHT_Z = 1.6;
const SETTLE_EPSILON = 0.0005;
const LIGHT_EPSILON = 0.5;
const EDGE_STEPS = 1000;
const PLAIN_EDGE: StickerEdge = { corner: 0, ring: 0, ringColor: "" };
const MS_PER_SECOND = 1000;
const WARM_TIMEOUT_MS = 200;
const WARM_RETRY_MS = 200;

interface PointerLike {
  clientX: number;
  clientY: number;
}

interface PeelState {
  hover: boolean;
  target: Light | null;
  wake: () => void;
  pointer: (at: PointerLike) => void;
  dispose: () => void;
}

const live = new WeakMap<HTMLElement, PeelState>();
const loading = new WeakSet<HTMLElement>();
const hovered = new WeakSet<HTMLElement>();
const active = new Set<PeelState>();
const running = new Set<PeelState>();

const prefersReducedMotion = () =>
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

const sourceUrl = (image: HTMLImageElement) => image.currentSrc || image.src;

function edgeOf(image: HTMLImageElement): StickerEdge {
  const side = Math.min(image.clientWidth, image.clientHeight);
  if (!side) return PLAIN_EDGE;
  const style = getComputedStyle(image);
  const ratio = (length: string) =>
    Math.round(((parseFloat(length) || 0) / side) * EDGE_STEPS) / EDGE_STEPS;
  const hasRing = style.outlineStyle !== "none";
  return {
    corner: ratio(style.borderTopLeftRadius),
    ring: hasRing ? ratio(style.outlineWidth) : 0,
    ringColor: hasRing ? style.outlineColor : "",
  };
}

function startPeel(
  image: HTMLImageElement,
  source: PeelSource
): PeelState | null {
  const host = image.parentElement;
  const renderer = peelRenderer();
  if (!host || !renderer) return null;
  const W = image.clientWidth;
  const H = image.clientHeight;
  if (!W || !H) return null;

  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  const size = Math.ceil(
    Math.hypot(W, H) * CANVAS_SCALE + 2 * (CANVAS_MARGIN + PEEL.curl)
  );
  const dpr = Math.min(window.devicePixelRatio || 1, MAX_PIXEL_RATIO);
  canvas.width = Math.round(size * dpr);
  canvas.height = Math.round(size * dpr);
  Object.assign(canvas.style, {
    position: "absolute",
    width: `${size}px`,
    height: `${size}px`,
    maxWidth: "none",
    pointerEvents: "none",
    zIndex: "3",
    left: `${image.offsetLeft + W / 2 - size / 2}px`,
    top: `${image.offsetTop + H / 2 - size / 2}px`,
  });
  const context = canvas.getContext("2d");
  if (!context) return null;

  const center = size / 2;
  const restLight = (): Light => ({
    x: center - W * REST_LIGHT_X,
    y: center - H * REST_LIGHT_Y,
    z: PEEL.light * REST_LIGHT_Z,
  });
  let amount = 0;
  let velocity = 0;
  let raf = 0;
  let last = 0;
  let dead = false;
  const light = restLight();

  const draw = () =>
    renderer.render(
      { source, size, dpr, width: W, height: H, amount, light },
      context
    );

  const hideImage = () => {
    const current = host.querySelector<HTMLImageElement>("img");
    if (current && current.style.visibility !== "hidden") {
      current.style.visibility = "hidden";
    }
  };

  const stop = () => {
    dead = true;
    cancelAnimationFrame(raf);
    canvas.remove();
    image.style.visibility = "";
    const current = host.querySelector<HTMLImageElement>("img");
    if (current) current.style.visibility = "";
    live.delete(host);
    active.delete(state);
    running.delete(state);
  };

  const frame = (now: number) => {
    raf = 0;
    if (dead) return;
    if (!host.isConnected) {
      stop();
      return;
    }
    hideImage();
    const step = last
      ? Math.min(MAX_STEP, Math.max(MIN_STEP, (now - last) / MS_PER_SECOND))
      : FIRST_STEP;
    last = now;
    const goal = state.hover ? PEEL.hoverPeel : 0;
    const omega =
      2 * Math.PI * (state.hover ? HOVER_FREQUENCY : REST_FREQUENCY);
    const damping = state.hover ? HOVER_DAMPING : REST_DAMPING;
    velocity +=
      (omega * omega * (goal - amount) - 2 * damping * omega * velocity) * step;
    amount += velocity * step;
    const aim = state.target ?? restLight();
    const follow = 1 - Math.exp(-step / LIGHT_SMOOTHING);
    light.x += (aim.x - light.x) * follow;
    light.y += (aim.y - light.y) * follow;
    light.z += (aim.z - light.z) * follow;
    source.tick(now);
    draw();
    const isMoving =
      Math.abs(amount - goal) > SETTLE_EPSILON ||
      Math.abs(velocity) > SETTLE_EPSILON ||
      Math.hypot(aim.x - light.x, aim.y - light.y) > LIGHT_EPSILON;
    if (isMoving || (state.hover && source.animated)) {
      raf = requestAnimationFrame(frame);
    } else {
      last = 0;
      if (!state.hover) stop();
    }
  };

  const state: PeelState = {
    hover: false,
    target: null,
    dispose: () => stop(),
    wake: () => {
      if (!raf && !dead) raf = requestAnimationFrame(frame);
    },
    pointer: (at) => {
      const box = canvas.getBoundingClientRect();
      state.target = state.hover
        ? { x: at.clientX - box.left, y: at.clientY - box.top, z: PEEL.light }
        : null;
    },
  };

  if (!draw()) return null;
  if (getComputedStyle(host).position === "static") {
    host.style.position = "relative";
  }
  host.appendChild(canvas);
  image.style.visibility = "hidden";
  running.add(state);
  return state;
}

function releaseAll(except?: PeelState) {
  active.forEach((state) => {
    if (state === except) return;
    state.hover = false;
    state.target = null;
    state.wake();
  });
  active.clear();
}

function engage(state: PeelState, at?: PointerLike) {
  releaseAll(state);
  state.hover = true;
  active.add(state);
  if (at) state.pointer(at);
  state.wake();
}

function begin(
  owner: HTMLElement,
  image: HTMLImageElement,
  source: PeelSource,
  at?: PointerLike
) {
  const state = startPeel(image, source);
  if (!state) return;
  live.set(owner, state);
  engage(state, at);
}

const isPressing = () => document.documentElement.matches(":active");

const isBusy = (image: HTMLImageElement) =>
  isPressing() || image.closest("[data-wait]") !== null;

function whenFree(image: HTMLImageElement, run: () => void) {
  const attempt = () => {
    if (!image.isConnected) return;
    if (isBusy(image)) {
      setTimeout(() => whenFree(image, run), WARM_RETRY_MS);
    } else {
      run();
    }
  };
  if (window.requestIdleCallback) {
    window.requestIdleCallback(attempt, { timeout: WARM_TIMEOUT_MS });
  } else {
    setTimeout(attempt, 0);
  }
}

export function peelWarm(image: HTMLImageElement) {
  if (prefersReducedMotion() || !image.naturalWidth) return;
  const url = sourceUrl(image);
  whenFree(image, () => {
    void loadPeelSource(url, edgeOf(image)).then((source) => {
      if (source) whenFree(image, () => peelRenderer()?.prepare(source));
    });
  });
}

export function peelReset() {
  [...running].forEach((state) => state.dispose());
}

export function peelHover(host: Element, isOn: boolean, at?: PointerLike) {
  const image = host.querySelector("img");
  const owner = image?.parentElement;
  if (!isOn) {
    if (owner) hovered.delete(owner);
    releaseAll();
    return;
  }
  if (!image || !owner || !image.complete || !image.naturalWidth) return;
  if (prefersReducedMotion()) return;
  hovered.add(owner);
  const existing = live.get(owner);
  if (existing) {
    engage(existing, at);
    return;
  }
  const url = sourceUrl(image);
  const edge = edgeOf(image);
  const ready = readyPeelSource(url, edge);
  if (ready) {
    begin(owner, image, ready, at);
    return;
  }
  if (loading.has(owner)) return;
  loading.add(owner);
  const point = at ? { clientX: at.clientX, clientY: at.clientY } : undefined;
  void loadPeelSource(url, edge).then((source) => {
    loading.delete(owner);
    if (!source || !hovered.has(owner) || !owner.isConnected) return;
    if (live.has(owner) || sourceUrl(image) !== url || isPressing()) return;
    begin(owner, image, source, point);
  });
}

export function isPeeled(host: Element) {
  const owner = host.querySelector("img")?.parentElement;
  return Boolean(owner && live.get(owner)?.hover);
}

export function peelMove(host: Element, at: PointerLike) {
  const image = host.querySelector("img");
  const owner = image?.parentElement;
  if (!image || !owner) return;
  const state = live.get(owner);
  if (!state?.hover) {
    if (readyPeelSource(sourceUrl(image), edgeOf(image))) {
      peelHover(host, true, at);
    }
    return;
  }
  state.pointer(at);
  state.wake();
}

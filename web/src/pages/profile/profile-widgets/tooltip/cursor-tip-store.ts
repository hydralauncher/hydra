import type { TipContent } from "./tip-content";

const OFFSET_X = 14;
const OFFSET_Y = 18;
const FLIP_GAP = 14;
const EDGE_MARGIN = 8;
const WATCHED_EVENTS = ["pointermove", "pointerdown", "scroll", "blur"];

export const TIP_TARGET_ATTRIBUTE = "data-tip-target";

interface TipPoint {
  clientX: number;
  clientY: number;
}

let content: TipContent | null = null;
let point: [number, number] | null = null;
let element: HTMLElement | null = null;
let hovered: Element | null = null;
let isWatching = false;
const listeners = new Set<() => void>();

const emit = () => listeners.forEach((listener) => listener());

export const subscribeTip = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export const getTip = () => content;

export function placeTip() {
  if (!element || !point) return;
  const [px, py] = point;
  const width = element.offsetWidth;
  const height = element.offsetHeight;
  let x = px + OFFSET_X;
  let y = py + OFFSET_Y;
  if (x + width > window.innerWidth - EDGE_MARGIN) x = px - width - FLIP_GAP;
  if (y + height > window.innerHeight - EDGE_MARGIN) y = py - height - FLIP_GAP;
  x = Math.max(x, EDGE_MARGIN);
  y = Math.max(y, EDGE_MARGIN);
  element.style.transform = `translate(${Math.round(x)}px, ${Math.round(y)}px)`;
  element.style.opacity = "1";
}

export function setTipElement(next: HTMLElement | null) {
  element = next;
  placeTip();
}

const watcher = (event: Event) => {
  const target = event.target;
  if (
    event.type === "pointermove" &&
    target instanceof Element &&
    target.closest(`[${TIP_TARGET_ATTRIBUTE}]`)
  ) {
    return;
  }
  if (event.type === "pointermove") leaveTarget();
  hideTip();
};

function startWatching() {
  if (isWatching) return;
  isWatching = true;
  WATCHED_EVENTS.forEach((type) =>
    window.addEventListener(type, watcher, true)
  );
  document.addEventListener("pointerleave", watcher);
}

function stopWatching() {
  if (!isWatching) return;
  isWatching = false;
  WATCHED_EVENTS.forEach((type) =>
    window.removeEventListener(type, watcher, true)
  );
  document.removeEventListener("pointerleave", watcher);
}

export function enterTarget(target: Element) {
  if (hovered && !hovered.contains(target)) hideTip();
  hovered = target;
}

export function leaveTarget() {
  hovered = null;
}

export const isMissedEntry = (target: Element, pointed: EventTarget) =>
  target !== hovered &&
  pointed instanceof Element &&
  pointed.closest(`[${TIP_TARGET_ATTRIBUTE}]`) === target;

export function showTip(next: TipContent, at: TipPoint) {
  point = [at.clientX, at.clientY];
  content = next;
  emit();
  startWatching();
  requestAnimationFrame(placeTip);
}

export function moveTip(at: TipPoint) {
  if (!content) return;
  point = [at.clientX, at.clientY];
  placeTip();
}

export function hideTip() {
  stopWatching();
  if (!content) return;
  content = null;
  emit();
}

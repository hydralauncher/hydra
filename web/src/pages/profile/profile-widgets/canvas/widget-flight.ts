import { slam, thud, widgetEl } from "./drop-motion";
import { playFlightSound } from "./edit-sounds";
import { wakeEditSounds } from "./edit-sound-player";
import { maxScroll, revealScroll, scrollParent, slotRect } from "./page-scroll";
import "./widget-flight.scss";

export interface Thumb {
  node: HTMLElement;
  rect: DOMRect;
}

interface FlightRequest {
  id: string;
  thumb: Thumb;
  onLand: () => void;
}

interface PageScroll {
  from: number;
  to: number;
  start: number;
  duration: number;
  written: number;
}

interface Flight {
  id: string;
  el: HTMLElement;
  thumb: HTMLElement;
  rect: DOMRect;
  start: number;
  duration: number;
  timer: number;
  landedAt: number | null;
  onLand: () => void;
  stopSound: () => void;
  scroll: PageScroll | null;
  pageX: number;
  pageY: number;
  aimScroll: number;
  offsetX: number;
  offsetY: number;
  offsetFrom: number;
}

const BASE_MS = 620;
const EXTRA_MS = 260;
const EXTRA_MS_PER_PX = 0.22;
const SCROLL_SHARE = 0.72;
const LANDING = 0.84;
const ARC_PX = 36;
const ARC_SCALE = 0.08;
const ARC_TURN = -4;
const THUD_DELAY = 110;
const SAFETY_MS = 1500;
const MAX_STEP_MS = 40;
const FADE_FROM = 0.7;
const LOST_FADE_MS = 120;
const GLOW_MS = 900;
const SCROLL_TOLERANCE = 1;
const MOVE_TOLERANCE = 1;
const MIN_SCROLL_DISTANCE = 1;
const MIN_FADE_SHARE = 0.01;
const PLAIN_WIDTH = 120;
const PLAIN_HEIGHT = 68;
const SCROLL_KEYS = new Set([
  "ArrowUp",
  "ArrowDown",
  "PageUp",
  "PageDown",
  "Home",
  "End",
  " ",
]);

const clamp01 = (value: number) => Math.max(0, Math.min(1, value));

const easeFlight = (t: number) =>
  t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2;

const easeScroll = (t: number) =>
  t < 0.5 ? 2 * t ** 2 : 1 - (-2 * t + 2) ** 2 / 2;

const scrollAt = (scroll: PageScroll, time: number) =>
  scroll.from +
  (scroll.to - scroll.from) *
    easeScroll(clamp01((time - scroll.start) / scroll.duration));

export function takeThumb(source: HTMLElement | null, name: string): Thumb {
  const mini = source?.querySelector<HTMLElement>(".mini");
  if (mini) {
    const node = mini.cloneNode(true) as HTMLElement;
    for (const image of node.querySelectorAll("img")) {
      image.loading = "eager";
      image.decoding = "sync";
    }
    return { node, rect: mini.getBoundingClientRect() };
  }
  const node = document.createElement("span");
  node.className = "widget-flight__name";
  node.textContent = name;
  const box = source?.getBoundingClientRect();
  const x = box ? box.left + box.width / 2 : window.innerWidth / 2;
  const y = box ? box.top + box.height / 2 : window.innerHeight / 2;
  const rect = new DOMRect(
    x - PLAIN_WIDTH / 2,
    y - PLAIN_HEIGHT / 2,
    PLAIN_WIDTH,
    PLAIN_HEIGHT
  );
  return { node, rect };
}

function glow(grid: HTMLElement, el: HTMLElement) {
  const color = getComputedStyle(grid).getPropertyValue("--pw-highlight");
  el.animate(
    [
      { boxShadow: `0 0 0 3px ${color}, 0 0 40px ${color}` },
      { boxShadow: "0 0 0 3px transparent, 0 0 40px transparent" },
    ],
    { duration: GLOW_MS, easing: "ease-out" }
  );
}

export function createFlights(grid: HTMLElement, layer: HTMLElement) {
  const scroller = scrollParent(grid);
  const flights = new Set<Flight>();
  let scroll: PageScroll | null = null;
  let released = 0;
  let raf = 0;
  let clock = 0;
  let last = Number.NaN;

  const releaseScroll = () => {
    if (!scroll) return;
    released = scroll.written;
    scroll = null;
  };

  const remove = (flight: Flight) => {
    if (flight.landedAt === null) flight.stopSound();
    window.clearTimeout(flight.timer);
    flights.delete(flight);
    flight.el.removeAttribute("data-wait");
    flight.thumb.remove();
  };

  const land = (flight: Flight, at: number) => {
    if (flight.landedAt !== null) return;
    flight.landedAt = at;
    flight.el.removeAttribute("data-wait");
    slam(flight.el);
    thud(grid, flight.id, THUD_DELAY, "add");
    glow(grid, flight.el);
    flight.onLand();
  };

  const lose = (flight: Flight) => {
    window.clearTimeout(flight.timer);
    flights.delete(flight);
    const { thumb } = flight;
    const { opacity } = thumb.style;
    thumb.animate([{ opacity: opacity || "1" }, { opacity: "0" }], {
      duration: LOST_FADE_MS,
      fill: "forwards",
    });
    window.setTimeout(() => thumb.remove(), LOST_FADE_MS);
    if (!flights.size) releaseScroll();
  };

  const forceLanding = (flight: Flight) => {
    if (!flight.el.isConnected) {
      lose(flight);
      return;
    }
    if (scroll) scroller.scrollTop = scroll.to;
    releaseScroll();
    land(flight, performance.now());
    remove(flight);
  };

  const moveScroll = (time: number) => {
    const now = scroller.scrollTop;
    if (!scroll) return now;
    const wasClamped =
      scroll.written > now && maxScroll(scroller) - now < SCROLL_TOLERANCE;
    if (Math.abs(now - scroll.written) > SCROLL_TOLERANCE && !wasClamped) {
      releaseScroll();
      return now;
    }
    scroller.scrollTop = scrollAt(scroll, time);
    scroll.written = scroller.scrollTop;
    return scroll.written;
  };

  const step = (now: number) => {
    clock += Number.isNaN(last) ? 0 : Math.min(MAX_STEP_MS, now - last);
    last = now;
    const time = clock;
    const area = layer.getBoundingClientRect();
    const before = scroller.scrollTop;
    const slots = new Map<Flight, DOMRect>();
    for (const flight of flights) {
      if (flight.el.isConnected) slots.set(flight, slotRect(grid, flight.el));
      else lose(flight);
    }
    if (scroll && Number.isNaN(scroll.start)) scroll.start = time;
    const scrolled = moveScroll(time);

    for (const [flight, slot] of slots) {
      if (Number.isNaN(flight.start)) flight.start = time;
      const { rect, start, duration } = flight;
      const t = clamp01((time - start) / duration);
      const eased = easeFlight(t);
      const up = Math.sin(Math.PI * t);
      const pageX = slot.left + slot.width / 2;
      const pageY = slot.top + slot.height / 2 + before;
      const landsAt = start + duration * LANDING;
      const aimScroll =
        scroll && t < LANDING ? scrollAt(scroll, landsAt) : scrolled;

      const left = clamp01(
        (LANDING - t) / Math.max(LANDING - flight.offsetFrom, MIN_FADE_SHARE)
      );
      const fade = easeScroll(left);
      let offsetX = flight.offsetX * fade;
      let offsetY = flight.offsetY * fade;
      const hasNewScroll = flight.scroll !== scroll && t < LANDING;
      const hasMoved =
        Math.abs(flight.pageX - pageX) + Math.abs(flight.pageY - pageY) >
        MOVE_TOLERANCE;
      if (hasNewScroll || hasMoved) {
        const jump = hasNewScroll
          ? (scroll ? aimScroll : released) - flight.aimScroll
          : 0;
        offsetX += (flight.pageX - pageX) * eased;
        offsetY += (flight.pageY - pageY + jump) * eased;
        flight.offsetX = offsetX;
        flight.offsetY = offsetY;
        flight.offsetFrom = t;
        flight.pageX = pageX;
        flight.pageY = pageY;
      }
      flight.scroll = scroll;
      flight.aimScroll = aimScroll;

      const x =
        (rect.left + rect.width / 2) * (1 - eased) +
        pageX * eased +
        offsetX -
        rect.width / 2 -
        area.left;
      const y =
        (rect.top + rect.height / 2) * (1 - eased) +
        (pageY - aimScroll) * eased +
        offsetY -
        rect.height / 2 -
        area.top -
        ARC_PX * up;
      const fit = Math.min(slot.width / rect.width, slot.height / rect.height);
      const scale = 1 + (fit - 1) * eased + ARC_SCALE * up;
      flight.thumb.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px) scale(${scale.toFixed(3)}) rotate(${(ARC_TURN * up).toFixed(2)}deg)`;

      if (t >= LANDING) {
        land(flight, now);
        const faded =
          (now - (flight.landedAt ?? now)) / (duration * (1 - LANDING));
        flight.thumb.style.opacity = (
          FADE_FROM * Math.max(0, 1 - faded)
        ).toFixed(2);
        if (faded >= 1) remove(flight);
      }
    }

    if (flights.size) {
      raf = requestAnimationFrame(step);
      return;
    }
    raf = 0;
    last = Number.NaN;
    scroll = null;
  };

  const claimScroll = (to: number, duration: number) => {
    const now = scroller.scrollTop;
    if (scroll ? scroll.to === to : Math.abs(to - now) < MIN_SCROLL_DISTANCE)
      return;
    scroll = {
      from: now,
      to,
      start: Number.NaN,
      duration: duration * SCROLL_SHARE,
      written: now,
    };
  };

  const planScroll = (el: HTMLElement) => {
    const now = scroller.scrollTop;
    const rest = scroll ? scroll.to - now : 0;
    const area = layer.getBoundingClientRect();
    return revealScroll(scroller, area, slotRect(grid, el), rest);
  };

  const fly = ({ id, thumb: { node, rect }, onLand }: FlightRequest) => {
    const el = widgetEl(grid, id);
    if (!el) return;
    wakeEditSounds();
    const now = scroller.scrollTop;
    const to = planScroll(el);
    const slot = slotRect(grid, el);
    const area = layer.getBoundingClientRect();
    const duration =
      BASE_MS + Math.min(EXTRA_MS, Math.abs(to - now) * EXTRA_MS_PER_PX);
    claimScroll(to, duration);

    const thumb = document.createElement("div");
    thumb.className = "widget-flight";
    thumb.setAttribute("aria-hidden", "true");
    thumb.style.width = `${rect.width}px`;
    thumb.style.height = `${rect.height}px`;
    thumb.style.transform = `translate(${rect.left - area.left}px, ${rect.top - area.top}px)`;
    thumb.append(node);
    layer.append(thumb);
    el.setAttribute("data-wait", "");

    const flight: Flight = {
      id,
      el,
      thumb,
      rect,
      start: Number.NaN,
      duration,
      timer: window.setTimeout(
        () => forceLanding(flight),
        duration + SAFETY_MS
      ),
      landedAt: null,
      onLand,
      stopSound: playFlightSound(
        rect,
        new DOMRect(slot.left, slot.top - (to - now), slot.width, slot.height),
        duration,
        LANDING
      ),
      scroll,
      pageX: slot.left + slot.width / 2,
      pageY: slot.top + slot.height / 2 + now,
      aimScroll: to,
      offsetX: 0,
      offsetY: 0,
      offsetFrom: 0,
    };
    flights.add(flight);
    if (!raf) raf = requestAnimationFrame(step);
  };

  const cancelAll = () => {
    cancelAnimationFrame(raf);
    raf = 0;
    last = Number.NaN;
    scroll = null;
    for (const flight of flights) remove(flight);
  };

  const cancel = (id: string) => {
    for (const flight of flights) if (flight.id === id) remove(flight);
  };

  const isInBox = (event: Event) =>
    event.target instanceof Element &&
    event.target.closest(".edit-tray") !== null;

  const onScrollGesture = (event: Event) => {
    if (!isInBox(event)) releaseScroll();
  };

  const onKey = (event: KeyboardEvent) => {
    if (SCROLL_KEYS.has(event.key) && !isInBox(event)) releaseScroll();
  };

  window.addEventListener("wheel", onScrollGesture, { passive: true });
  window.addEventListener("touchmove", onScrollGesture, { passive: true });
  window.addEventListener("keydown", onKey);

  const dispose = () => {
    cancelAll();
    window.removeEventListener("wheel", onScrollGesture);
    window.removeEventListener("touchmove", onScrollGesture);
    window.removeEventListener("keydown", onKey);
  };

  return { fly, planScroll, releaseScroll, cancel, cancelAll, dispose };
}

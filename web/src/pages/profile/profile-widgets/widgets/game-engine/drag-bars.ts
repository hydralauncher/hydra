import type { DragBar, DragTrack, EnginePage } from "./engine-types";

interface Drag {
  bar: DragBar;
  element: HTMLElement;
  track: DragTrack;
  pointerId: number;
  offset: number;
}

const BLOCKED_WHILE_DRAGGING = [
  "pointerover",
  "mouseover",
  "mousemove",
  "selectstart",
  "dragstart",
];

const project = ({ a, b }: DragTrack, event: PointerEvent) => {
  const x = b[0] - a[0];
  const y = b[1] - a[1];
  const square = x * x + y * y;
  const length = Math.sqrt(square);
  const u = event.clientX - a[0];
  const v = event.clientY - a[1];
  return {
    fraction: (u * x + v * y) / square,
    distance: Math.abs(u * y - v * x) / length,
    length,
  };
};

export function attachDragBars(page: EnginePage, bars: readonly DragBar[]) {
  if (!bars.length) return;
  let drag: Drag | null = null;
  let skipClick = false;

  const put = (current: Drag, value: number) => {
    const fraction = Math.max(0, Math.min(1, value));
    current.bar.go(fraction, current.element);
    if (current.element.isConnected) {
      current.bar.set(current.element, fraction);
    }
  };

  const stop = () => {
    const current = drag;
    if (!current) return;
    drag = null;
    const { bar, element } = current;
    element.classList.remove("drg");
    if (element.isConnected) bar.set(element, bar.value(element));
    bar.end?.();
  };

  const start = (event: PointerEvent) => {
    skipClick = false;
    const target = event.target as Element;
    if (event.button !== 0 || event.pointerType === "touch" || drag) return;
    if (target.closest("button")) return;
    for (const bar of bars) {
      const element = target.closest<HTMLElement>(bar.selector);
      if (!element) continue;
      const track = bar.track(element);
      if (!track) return;
      const { fraction, distance, length } = project(track, event);
      const handle = track.h / length;
      if (distance > track.w || fraction < -handle || fraction > 1 + handle) {
        return;
      }
      const value = bar.value(element);
      drag = { bar, element, track, pointerId: event.pointerId, offset: 0 };
      skipClick = true;
      element.classList.add("drg");
      try {
        element.setPointerCapture(event.pointerId);
      } catch {
        drag.offset = 0;
      }
      if (Math.abs(fraction - value) <= handle) drag.offset = fraction - value;
      else put(drag, fraction);
      event.stopImmediatePropagation();
      return;
    }
  };

  const move = (event: PointerEvent) => {
    const current = drag;
    if (!current || event.pointerId !== current.pointerId) return;
    event.stopImmediatePropagation();
    if (!(event.buttons & 1) || !current.element.isConnected) {
      stop();
      return;
    }
    put(current, project(current.track, event).fraction - current.offset);
  };

  const release = (event: PointerEvent) => {
    if (!drag || event.pointerId !== drag.pointerId) return;
    event.stopImmediatePropagation();
    stop();
    setTimeout(() => {
      skipClick = false;
    }, 0);
  };

  page.listen("pointerdown", start, true);
  page.listen("pointermove", move, true);
  page.listen("pointerup", release, true);
  page.listen("pointercancel", release, true);
  for (const type of BLOCKED_WHILE_DRAGGING) {
    page.listen(
      type,
      (event: Event) => {
        if (!drag) return;
        event.stopImmediatePropagation();
        if (type === "selectstart" || type === "dragstart") {
          event.preventDefault();
        }
      },
      true
    );
  }
  page.listen(
    "click",
    (event: Event) => {
      if (!skipClick) return;
      skipClick = false;
      event.stopImmediatePropagation();
      event.preventDefault();
    },
    true
  );
  window.addEventListener("blur", stop, { signal: page.signal });
}

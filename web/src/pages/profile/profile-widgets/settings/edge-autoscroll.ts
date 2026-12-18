const BAND_VIEWPORT_SHARE = 0.12;
const BAND_MAX_SHARE = 1 / 3;
const BAND_INSET = 12;
const MAX_SPEED = 900;
const MAX_FRAME_MS = 50;
const FIRST_FRAME_MS = 16;
const MS_PER_SECOND = 1000;

const isScrollable = (element: HTMLElement) => {
  const { overflowY } = getComputedStyle(element);
  return (
    (overflowY === "auto" || overflowY === "scroll") &&
    element.scrollHeight > element.clientHeight
  );
};

export function findScroller(from: HTMLElement) {
  for (let node = from.parentElement; node; node = node.parentElement) {
    if (isScrollable(node)) return node;
  }
  return null;
}

export function createEdgeAutoscroll(
  scroller: HTMLElement,
  content: HTMLElement,
  rowHeight: number,
  onScroll: () => void
) {
  let pointerY: number | null = null;
  let frame = 0;
  let last = 0;
  let carry = 0;

  const speedAt = (clientY: number) => {
    const { top, bottom } = scroller.getBoundingClientRect();
    const band = Math.min(
      Math.max(rowHeight, window.innerHeight * BAND_VIEWPORT_SHARE),
      (bottom - top) * BAND_MAX_SHARE
    );
    const fromTop = clientY - (top + BAND_INSET);
    const fromBottom = bottom - BAND_INSET - clientY;
    if (fromTop < band) {
      return -MAX_SPEED * (1 - Math.max(fromTop, 0) / band) ** 2;
    }
    if (fromBottom < band) {
      return MAX_SPEED * (1 - Math.max(fromBottom, 0) / band) ** 2;
    }
    return 0;
  };

  const tick = (now: number) => {
    frame = 0;
    if (pointerY === null) return;
    const speed = speedAt(pointerY);
    if (!speed) {
      last = 0;
      carry = 0;
      return;
    }
    const elapsed = last ? Math.min(now - last, MAX_FRAME_MS) : FIRST_FRAME_MS;
    last = now;
    const view = scroller.getBoundingClientRect();
    const box = content.getBoundingClientRect();
    const room =
      speed > 0
        ? box.bottom - (view.bottom - BAND_INSET)
        : view.top + BAND_INSET - box.top;
    if (room <= 0) {
      last = 0;
      carry = 0;
      return;
    }
    carry += (speed * elapsed) / MS_PER_SECOND;
    const whole = Math.trunc(carry);
    carry -= whole;
    const before = scroller.scrollTop;
    scroller.scrollTop =
      before + Math.sign(whole) * Math.min(Math.abs(whole), Math.ceil(room));
    if (scroller.scrollTop !== before) onScroll();
    else if (whole !== 0) {
      last = 0;
      carry = 0;
      return;
    }
    frame = requestAnimationFrame(tick);
  };

  return {
    update: (clientY: number) => {
      pointerY = clientY;
      if (!frame) frame = requestAnimationFrame(tick);
    },
    stop: () => {
      pointerY = null;
      cancelAnimationFrame(frame);
      frame = 0;
      last = 0;
      carry = 0;
    },
  };
}

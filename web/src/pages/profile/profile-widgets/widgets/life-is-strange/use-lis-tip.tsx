import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  type FocusEvent,
  type PointerEvent,
  type RefObject,
} from "react";

const VIEWPORT_MARGIN_PX = 4;
const CURSOR_GAP_PX = 22;
const CURSOR_HEIGHT_PX = 20;
const TAIL_ROOM_PX = 34;
const TAIL_START_PX = -20;
const TAIL_END_PX = 8;
const TAIL_TOP_PX = -24;
const MAX_WIDTH_PX = 250;
const KEYBOARD_SPOT = { x: 0.6, y: 0.35 };

interface Spot {
  x: number;
  y: number;
  isKeyboard: boolean;
}

interface ActiveTip {
  host: HTMLElement;
  element: HTMLElement;
  release: () => void;
}

const tipHost = (target: EventTarget | null) =>
  target instanceof Element ? target.closest<HTMLElement>(".lis-host") : null;

function placeTip(tip: HTMLElement, scale: number, spot: Spot) {
  const { x, y, isKeyboard } = spot;
  const viewWidth = document.documentElement.clientWidth;
  const viewHeight = window.innerHeight;
  const margin = VIEWPORT_MARGIN_PX;
  const gap = CURSOR_GAP_PX * scale;
  const tail = TAIL_ROOM_PX * scale;
  tip.style.maxWidth = `${Math.min(MAX_WIDTH_PX, (viewWidth - margin * 2) / scale)}px`;
  const width = tip.offsetWidth * scale;
  const height = tip.offsetHeight * scale;

  const overflowsRight = x + gap + width > viewWidth - margin;
  const isLeft =
    overflowsRight && (x - gap - width >= margin || x > viewWidth / 2);
  const overflowsTop = y - gap - height < margin;
  const isBelow =
    overflowsTop &&
    (y + gap + tail + height <= viewHeight - margin || y < viewHeight / 2);

  const below = y + gap + (isKeyboard ? 0 : CURSOR_HEIGHT_PX * scale);
  const left = isLeft ? x - gap - width : x + gap;
  const top = isBelow ? below : y - gap - height;
  const clamp = (value: number, room: number) =>
    Math.max(margin, Math.min(room - margin, value));
  tip.style.transform = `translate(${clamp(left, viewWidth - width)}px, ${clamp(top, viewHeight - height)}px) scale(${scale})`;

  const pointer = tip.querySelector<HTMLElement>(".lis-tip__tail");
  if (!pointer) return;
  pointer.style.left = `${isLeft ? tip.offsetWidth - TAIL_END_PX : TAIL_START_PX}px`;
  pointer.style.top = `${isBelow ? TAIL_TOP_PX : tip.offsetHeight - TAIL_END_PX}px`;
  pointer.style.transform = `scale(${isLeft ? 1 : -1}, ${isBelow ? 1 : -1})`;
}

function closeOn(host: HTMLElement, close: () => void) {
  const listeners = new AbortController();
  const { signal } = listeners;
  const onDown = ({ target }: globalThis.PointerEvent) => {
    if (!(target instanceof Node) || !host.contains(target)) close();
  };
  const onKey = ({ key }: KeyboardEvent) => {
    if (key === "Escape") close();
  };
  window.addEventListener("scroll", close, { capture: true, signal });
  window.addEventListener("resize", close, { signal });
  document.addEventListener("pointerdown", onDown, { capture: true, signal });
  document.addEventListener("keydown", onKey, { signal });
  return () => listeners.abort();
}

export function useLisTip(
  cardRef: RefObject<HTMLElement | null>,
  isEditing: boolean
) {
  const active = useRef<ActiveTip | null>(null);

  const hide = useCallback(() => {
    const tip = active.current;
    if (!tip) return;
    active.current = null;
    tip.release();
    if (tip.element.matches(":popover-open")) tip.element.hidePopover();
  }, []);

  useEffect(() => {
    if (isEditing) hide();
  }, [isEditing, hide]);

  useEffect(() => hide, [hide]);

  return useMemo(() => {
    const show = (host: HTMLElement, spot: Spot) => {
      const card = cardRef.current;
      const element = host.querySelector<HTMLElement>(":scope > .lis-tip");
      if (isEditing || !card || !element) return;
      if (active.current?.element !== element) {
        hide();
        element.showPopover();
        active.current = { host, element, release: closeOn(host, hide) };
      }
      const scale = card.getBoundingClientRect().width / card.offsetWidth;
      placeTip(element, scale, spot);
    };

    const follow = (event: PointerEvent) => {
      const host = tipHost(event.target);
      if (host) {
        show(host, { x: event.clientX, y: event.clientY, isKeyboard: false });
      } else if (!active.current?.host.matches(":focus-visible")) {
        hide();
      }
    };

    return {
      onPointerDown: follow,
      onPointerMove: follow,
      onPointerLeave: (event: PointerEvent) => {
        if (event.pointerType === "mouse") hide();
      },
      onFocus: ({ target }: FocusEvent) => {
        const host = tipHost(target);
        if (!host?.matches(":focus-visible")) return;
        const box = host.getBoundingClientRect();
        show(host, {
          x: box.left + box.width * KEYBOARD_SPOT.x,
          y: box.top + box.height * KEYBOARD_SPOT.y,
          isKeyboard: true,
        });
      },
      onBlur: ({ target }: FocusEvent) => {
        if (tipHost(target) === active.current?.host) hide();
      },
    };
  }, [cardRef, hide, isEditing]);
}

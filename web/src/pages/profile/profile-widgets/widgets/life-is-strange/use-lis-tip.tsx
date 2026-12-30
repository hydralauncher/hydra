import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type FocusEvent,
  type PointerEvent,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";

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
  html: string;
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
  tip.style.visibility = "visible";

  const pointer = tip.querySelector<HTMLElement>(".lis-tip__tail");
  if (!pointer) return;
  pointer.style.left = `${isLeft ? tip.offsetWidth - TAIL_END_PX : TAIL_START_PX}px`;
  pointer.style.top = `${isBelow ? TAIL_TOP_PX : tip.offsetHeight - TAIL_END_PX}px`;
  pointer.style.transform = `scale(${isLeft ? 1 : -1}, ${isBelow ? 1 : -1})`;
}

export function useLisTip(
  cardRef: RefObject<HTMLElement | null>,
  isEditing: boolean
) {
  const [tip, setTip] = useState<ActiveTip | null>(null);
  const tipRef = useRef<HTMLSpanElement>(null);
  const spotRef = useRef<Spot>({ x: 0, y: 0, isKeyboard: false });

  const place = useCallback(() => {
    const card = cardRef.current;
    if (!card || !tipRef.current) return;
    const scale = card.getBoundingClientRect().width / card.offsetWidth;
    placeTip(tipRef.current, scale, spotRef.current);
  }, [cardRef]);

  const show = (host: HTMLElement, spot: Spot) => {
    const source = host.querySelector(":scope > .lis-tip");
    if (isEditing || !source) return;
    spotRef.current = spot;
    if (tip?.host === host) place();
    else setTip({ host, html: source.innerHTML });
  };

  const follow = (event: PointerEvent) => {
    const host = tipHost(event.target);
    if (host) {
      show(host, { x: event.clientX, y: event.clientY, isKeyboard: false });
    } else if (tip && !tip.host.matches(":focus-visible")) {
      setTip(null);
    }
  };

  useLayoutEffect(() => {
    if (tip) place();
  }, [tip, place]);

  useEffect(() => {
    if (isEditing) setTip(null);
  }, [isEditing]);

  useEffect(() => {
    if (!tip) return;
    const close = () => setTip(null);
    const onDown = ({ target }: globalThis.PointerEvent) => {
      if (!(target instanceof Node) || !tip.host.contains(target)) close();
    };
    const onKey = ({ key }: KeyboardEvent) => {
      if (key === "Escape") close();
    };
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    document.addEventListener("pointerdown", onDown, true);
    document.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
      document.removeEventListener("pointerdown", onDown, true);
      document.removeEventListener("keydown", onKey);
    };
  }, [tip]);

  const handlers = {
    onPointerDown: follow,
    onPointerMove: follow,
    onPointerLeave: (event: PointerEvent) => {
      if (event.pointerType === "mouse") setTip(null);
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
    onBlur: () => setTip(null),
  };

  const layer = tip
    ? createPortal(
        <div className="lis-tip-layer" role="tooltip">
          <span
            ref={tipRef}
            className="lis-tip"
            dangerouslySetInnerHTML={{ __html: tip.html }}
          />
        </div>,
        document.body
      )
    : null;

  return { handlers, layer };
}

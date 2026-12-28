import {
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from "react";
import { blockTextSelection } from "./block-text-selection";

export interface MarqueeBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

const THRESHOLD = 6;
const NO_MARQUEE = ".widget-frame, .widget-frame__hold";

export function useMarquee(
  gridRef: RefObject<HTMLDivElement | null>,
  enabled: boolean,
  onSelect: (ids: string[], additive: boolean) => void,
  blockClick: () => void
) {
  const [box, setBox] = useState<MarqueeBox | null>(null);
  const cancelRef = useRef<(() => void) | null>(null);

  useEffect(() => () => cancelRef.current?.(), []);

  const start = (event: ReactPointerEvent) => {
    if (!enabled || event.button !== 0) return;
    if ((event.target as HTMLElement).closest(NO_MARQUEE)) return;
    const grid = gridRef.current;
    if (!grid) return;
    const x0 = event.clientX;
    const y0 = event.clientY;
    const additive = event.shiftKey;
    let active = false;
    cancelRef.current?.();
    const allowTextSelection = blockTextSelection();
    const listeners = new AbortController();

    const stop = () => {
      allowTextSelection();
      listeners.abort();
      cancelRef.current = null;
      setBox(null);
    };

    const move = (e: PointerEvent) => {
      const dx = e.clientX - x0;
      const dy = e.clientY - y0;
      if (!active && Math.hypot(dx, dy) < THRESHOLD) return;
      active = true;
      const rect = grid.getBoundingClientRect();
      setBox({
        x: Math.min(x0, e.clientX) - rect.left,
        y: Math.min(y0, e.clientY) - rect.top,
        w: Math.abs(dx),
        h: Math.abs(dy),
      });
    };

    const up = (e: PointerEvent) => {
      stop();
      if (!active) return;
      blockClick();
      const left = Math.min(x0, e.clientX);
      const right = Math.max(x0, e.clientX);
      const top = Math.min(y0, e.clientY);
      const bottom = Math.max(y0, e.clientY);
      const ids = Array.from(
        grid.querySelectorAll<HTMLElement>("article[data-wid]:not([inert])")
      )
        .filter((el) => {
          const b = el.getBoundingClientRect();
          return (
            b.left < right && b.right > left && b.top < bottom && b.bottom > top
          );
        })
        .map((el) => el.dataset.wid as string);
      if (ids.length) onSelect(ids, additive);
    };

    const { signal } = listeners;
    cancelRef.current = stop;
    window.addEventListener("pointermove", move, { signal });
    window.addEventListener("pointerup", up, { signal });
    window.addEventListener("pointercancel", stop, { signal });
    window.addEventListener("blur", stop, { signal });
  };

  return { box, start };
}

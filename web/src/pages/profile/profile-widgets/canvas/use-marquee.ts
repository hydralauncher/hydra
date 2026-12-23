import {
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
const NO_MARQUEE = ".widget-frame, .widget-frame__resize";

export function useMarquee(
  gridRef: RefObject<HTMLDivElement | null>,
  enabled: boolean,
  onSelect: (ids: string[], additive: boolean) => void,
  blockClick: () => void
) {
  const [box, setBox] = useState<MarqueeBox | null>(null);

  const start = (event: ReactPointerEvent) => {
    if (!enabled || event.button !== 0) return;
    if ((event.target as HTMLElement).closest(NO_MARQUEE)) return;
    const grid = gridRef.current;
    if (!grid) return;
    const x0 = event.clientX;
    const y0 = event.clientY;
    const additive = event.shiftKey;
    let active = false;
    const allowTextSelection = blockTextSelection();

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
      allowTextSelection();
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (!active) return;
      blockClick();
      const left = Math.min(x0, e.clientX);
      const right = Math.max(x0, e.clientX);
      const top = Math.min(y0, e.clientY);
      const bottom = Math.max(y0, e.clientY);
      const ids = Array.from(
        grid.querySelectorAll<HTMLElement>("article[data-wid]")
      )
        .filter((el) => {
          const b = el.getBoundingClientRect();
          return (
            b.left < right && b.right > left && b.top < bottom && b.bottom > top
          );
        })
        .map((el) => el.dataset.wid as string);
      setBox(null);
      if (ids.length) onSelect(ids, additive);
    };

    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  return { box, start };
}

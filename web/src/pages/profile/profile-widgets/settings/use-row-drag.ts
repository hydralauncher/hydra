import { useCallback } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";

const START_DISTANCE = 4;
const OVERSHOOT = 0.4;
const SETTLE_MS = 200;
const LIFT_CLASS = "sortable-list__row--lift";
const EASE = "transform 0.22s cubic-bezier(0.22, 1, 0.36, 1)";

export function useRowDrag(onDrop: (from: number, to: number) => void) {
  return useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      if (event.button !== 0) return;
      if ((event.target as Element).closest("button")) return;
      const row = event.currentTarget;
      const list = row.parentElement;
      if (!list) return;
      const rows = [...list.querySelectorAll<HTMLElement>("[data-drag]")];
      const from = rows.indexOf(row);
      if (from < 0) return;
      const rects = rows.map((item) => item.getBoundingClientRect());
      const step =
        rows.length > 1 ? rects[1].top - rects[0].top : rects[0].height;
      const startY = event.clientY;
      let isLifted = false;
      let to = from;

      const move = (moveEvent: PointerEvent) => {
        const dy = moveEvent.clientY - startY;
        if (!isLifted && Math.abs(dy) < START_DISTANCE) return;
        if (!isLifted) {
          isLifted = true;
          row.classList.add(LIFT_CLASS);
          rows.forEach((item) => {
            if (item !== row) item.style.transition = EASE;
          });
          document.body.style.cursor = "grabbing";
        }
        const low = rects[0].top - rects[from].top;
        const high = rects[rects.length - 1].top - rects[from].top;
        const offset = Math.max(
          low - step * OVERSHOOT,
          Math.min(high + step * OVERSHOOT, dy)
        );
        row.style.transform = `translateY(${offset}px) scale(1.02)`;
        to = Math.max(
          0,
          Math.min(rows.length - 1, from + Math.round(offset / step))
        );
        rows.forEach((item, index) => {
          if (item === row) return;
          let shift = 0;
          if (from < to && index > from && index <= to) shift = -step;
          if (to < from && index >= to && index < from) shift = step;
          item.style.transform = shift ? `translateY(${shift}px)` : "";
        });
      };

      const up = () => {
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        document.body.style.cursor = "";
        if (!isLifted) return;
        row.style.transition = EASE;
        row.style.transform = `translateY(${(to - from) * step}px)`;
        window.setTimeout(() => {
          rows.forEach((item) => {
            item.style.transition = "none";
            item.style.transform = "";
          });
          row.classList.remove(LIFT_CLASS);
          if (to !== from) onDrop(from, to);
          requestAnimationFrame(() =>
            rows.forEach((item) => {
              item.style.transition = "";
            })
          );
        }, SETTLE_MS);
      };

      event.preventDefault();
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
    },
    [onDrop]
  );
}

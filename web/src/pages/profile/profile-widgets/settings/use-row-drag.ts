import { useCallback, useEffect, useRef } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";
import { createEdgeAutoscroll, findScroller } from "./edge-autoscroll";

const START_DISTANCE = 4;
const SETTLE_MS = 200;
const LIFT_CLASS = "sortable-list__row--lift";
export const MOVING_CLASS = "sortable-list__row--moving";
export const ROW_EASE = "transform 0.22s cubic-bezier(0.22, 1, 0.36, 1)";

export function useRowDrag(onDrop: (fromKey: string, toKey: string) => void) {
  const latest = useRef(onDrop);
  useEffect(() => {
    latest.current = onDrop;
  });

  return useCallback((event: ReactPointerEvent<HTMLElement>) => {
    if (event.button !== 0) return;
    if ((event.target as Element).closest("button")) return;
    const row = event.currentTarget;
    const list = row.parentElement;
    if (!list) return;
    const rows = [...list.querySelectorAll<HTMLElement>("[data-drag]")];
    const from = rows.indexOf(row);
    if (from < 0) return;
    rows.forEach((item) => {
      item.style.transition = "none";
      item.style.transform = "";
      item.classList.remove(MOVING_CLASS);
    });
    const rects = rows.map((item) => item.getBoundingClientRect());
    const step =
      rows.length > 1 ? rects[1].top - rects[0].top : rects[0].height;
    const startY = event.clientY;
    const scroller = findScroller(list);
    const startScroll = scroller?.scrollTop ?? 0;
    let pointerY = startY;
    let isLifted = false;
    let to = from;

    const place = () => {
      const dy =
        pointerY - startY + (scroller ? scroller.scrollTop - startScroll : 0);
      const low = rects[0].top - rects[from].top;
      const high = rects[rects.length - 1].top - rects[from].top;
      const offset = Math.max(low, Math.min(high, dy));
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

    const autoscroll = scroller
      ? createEdgeAutoscroll(scroller, list, rects[from].height, place)
      : null;

    const move = (moveEvent: PointerEvent) => {
      pointerY = moveEvent.clientY;
      if (!isLifted && Math.abs(pointerY - startY) < START_DISTANCE) return;
      if (!isLifted) {
        isLifted = true;
        row.classList.add(LIFT_CLASS);
        rows.forEach((item) => {
          if (item !== row) item.style.transition = ROW_EASE;
        });
        document.body.style.cursor = "grabbing";
      }
      place();
      autoscroll?.update(pointerY);
    };

    const reset = () => {
      rows.forEach((item) => {
        item.style.transition = "none";
        item.style.transform = "";
      });
      row.classList.remove(LIFT_CLASS);
      requestAnimationFrame(() =>
        rows.forEach((item) => {
          item.style.transition = "";
        })
      );
    };

    const stop = () => {
      autoscroll?.stop();
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      document.body.style.cursor = "";
    };

    const cancel = () => {
      stop();
      if (isLifted) reset();
    };

    const up = () => {
      stop();
      if (!isLifted) return;
      const fromKey = row.dataset.drag;
      const toKey = rows[to].dataset.drag;
      row.style.transition = ROW_EASE;
      row.style.transform = `translateY(${(to - from) * step}px)`;
      window.setTimeout(() => {
        reset();
        if (fromKey && toKey && fromKey !== toKey) {
          latest.current(fromKey, toKey);
        }
      }, SETTLE_MS);
    };

    event.preventDefault();
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
  }, []);
}

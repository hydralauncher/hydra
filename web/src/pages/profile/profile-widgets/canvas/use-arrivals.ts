import { useCallback, useLayoutEffect, useRef, type RefObject } from "react";
import type { GridRect } from "../layout/grid-model";
import { toPlaced, type LayoutWidget } from "../layout/layout-document";
import { hideTip } from "../tooltip/cursor-tip-store";
import { prefersReducedMotion, widgetEl } from "./drop-motion";
import { revealScroll, scrollParent, slotRect } from "./page-scroll";
import { createFlights, type Thumb } from "./widget-flight";

interface ArrivalsOptions {
  gridRef: RefObject<HTMLDivElement | null>;
  layerRef: RefObject<HTMLDivElement | null>;
  isReady: boolean;
  narrow: boolean;
  widgets: readonly LayoutWidget[];
  keepOff: (rect: GridRect, scrollBy: number) => void;
  onArrived: (id: string) => void;
}

export function useArrivals({
  gridRef,
  layerRef,
  isReady,
  narrow,
  widgets,
  keepOff,
  onArrived,
}: Readonly<ArrivalsOptions>) {
  const flights = useRef<ReturnType<typeof createFlights> | null>(null);
  const pending = useRef<{ id: string; thumb: Thumb } | null>(null);

  useLayoutEffect(
    () => () => {
      flights.current?.dispose();
      flights.current = null;
    },
    [isReady, narrow]
  );

  useLayoutEffect(() => {
    const arrival = pending.current;
    pending.current = null;
    const widget = widgets.find((item) => item.id === arrival?.id);
    const grid = gridRef.current;
    const layer = layerRef.current;
    const el = widget && grid && widgetEl(grid, widget.id);
    if (!arrival || !el || !layer) return;
    const scroller = scrollParent(grid);

    if (prefersReducedMotion()) {
      const area = layer.getBoundingClientRect();
      const top = revealScroll(scroller, area, slotRect(grid, el));
      keepOff(toPlaced(widget), top - scroller.scrollTop);
      scroller.scrollTop = top;
      onArrived(widget.id);
      return;
    }

    hideTip();
    flights.current ??= createFlights(grid, layer);
    const { planScroll, fly } = flights.current;
    keepOff(toPlaced(widget), planScroll(el) - scroller.scrollTop);
    fly({ ...arrival, onLand: () => onArrived(widget.id) });
  }, [widgets, gridRef, layerRef, keepOff, onArrived]);

  const expect = useCallback((id: string, thumb: Thumb) => {
    pending.current = { id, thumb };
  }, []);

  const cancelAll = useCallback(() => flights.current?.cancelAll(), []);

  const makeWay = useCallback((id?: string) => {
    flights.current?.releaseScroll();
    if (id) flights.current?.cancel(id);
  }, []);

  return { expect, cancelAll, makeWay };
}

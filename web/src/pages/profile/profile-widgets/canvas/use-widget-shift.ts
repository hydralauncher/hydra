import { useLayoutEffect, useRef, type RefObject } from "react";
import { GRID_COLUMNS } from "../layout/grid-model";
import type { LayoutWidget } from "../layout/layout-document";
import { ROW_GAP, ROW_HEIGHT } from "./canvas-constants";
import { playShift, widgetEl } from "./drop-motion";
import { playShiftSound, type ShiftMove } from "./edit-sounds";

interface WidgetShiftOptions {
  gridRef: RefObject<HTMLDivElement | null>;
  enabled: boolean;
  widgets: readonly LayoutWidget[];
  handledRef: RefObject<string | null>;
}

export function useWidgetShift({
  gridRef,
  enabled,
  widgets,
  handledRef,
}: Readonly<WidgetShiftOptions>) {
  const before = useRef<ReadonlyMap<string, LayoutWidget["pos"]>>(new Map());

  useLayoutEffect(() => {
    const last = before.current;
    before.current = new Map(widgets.map(({ id, pos }) => [id, pos]));
    const handled = handledRef.current;
    handledRef.current = null;
    const grid = gridRef.current;
    if (!enabled || !grid) return;
    const stepX = (grid.clientWidth + ROW_GAP) / GRID_COLUMNS;
    const stepY = ROW_HEIGHT + ROW_GAP;
    const moves: ShiftMove[] = [];
    for (const { id, pos } of widgets) {
      const from = last.get(id);
      if (!from || id === handled) continue;
      if (from.col === pos.col && from.row === pos.row) continue;
      const el = widgetEl(grid, id);
      if (!el) continue;
      const dx = (pos.col - from.col) * stepX;
      const dy = (pos.row - from.row) * stepY;
      playShift(el, -dx, -dy);
      moves.push({ rect: el.getBoundingClientRect(), dx, dy });
    }
    playShiftSound(moves);
  }, [enabled, gridRef, handledRef, widgets]);
}

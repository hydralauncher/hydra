import {
  useCallback,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from "react";
import {
  GRID_COLUMNS,
  offeredRows,
  type GridRect,
  type PlacedWidget,
} from "../layout/grid-model";
import type { WidgetType } from "../layout/layout-document";
import { maxRows } from "../layout/layout-rules";
import { widgetSpec } from "../registry/widget-registry";
import {
  DRAG_THRESHOLD,
  DROP_EXTENSION,
  MAX_SCROLL_ELAPSED_MS,
  MAX_SCROLL_SPEED,
  MIN_RESIZE_HEIGHT_RATIO,
  MIN_RESIZE_WIDTH_RATIO,
  ROW_GAP,
  ROW_HEIGHT,
  SCROLL_EDGE,
  SCROLL_FRAME_MS,
  SCROLL_SPEED_DIVISOR,
} from "./canvas-constants";
import { blockTextSelection } from "./block-text-selection";
import { prefersReducedMotion, type PendingFlip } from "./drop-motion";
import { wakeKnock } from "./knock";
import { createLean } from "./lean";
import { scrollParent } from "./page-scroll";
import { pageTop } from "./use-page-area";

export type DragKind = "move" | "resize" | "new";

export interface DragInfo {
  kind: DragKind;
  id?: string;
  type?: WidgetType;
}

interface DragState extends DragInfo {
  x0: number;
  y0: number;
  x: number;
  y: number;
  started: boolean;
  ended: boolean;
  scroll0: number;
  speed: number;
  raf: number;
  frame: number;
  leanRaf: number;
  tilt: number;
  r0?: DOMRect;
  el?: HTMLElement;
  ghost?: GridRect;
}

export interface CanvasDragOptions {
  gridRef: RefObject<HTMLDivElement | null>;
  enabled: boolean;
  placed: readonly PlacedWidget[];
  onMove: (id: string, rect: GridRect) => void;
  onResize: (id: string, rect: GridRect) => void;
  onDrop: (type: WidgetType, rect: GridRect) => string | null;
  onDragStart: (info: DragInfo) => void;
}

const DRAG_VARS = [
  "--dx",
  "--dy",
  "--rw",
  "--rh",
  "--tilt",
  "--ox",
  "--oy",
] as const;

type DragVar = (typeof DRAG_VARS)[number];

function viewport(scroller: HTMLElement | null): DOMRect {
  if (!scroller || scroller === document.scrollingElement) {
    const top = pageTop();
    return new DOMRect(0, top, window.innerWidth, window.innerHeight - top);
  }
  return scroller.getBoundingClientRect();
}

const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value));

const reachableSizes = (widget: PlacedWidget) =>
  widgetSpec(widget.type as WidgetType).sizes.filter(
    ([w, h]) =>
      widget.col + w - 1 <= GRID_COLUMNS && widget.row + h - 1 <= maxRows()
  );

const sameRect = (a: GridRect | undefined | null, b: GridRect | null) =>
  Boolean(
    a && b && a.col === b.col && a.row === b.row && a.w === b.w && a.h === b.h
  );

export function useCanvasDrag(options: Readonly<CanvasDragOptions>) {
  const [drag, setDrag] = useState<DragInfo | null>(null);
  const [ghost, setGhost] = useState<GridRect | null>(null);
  const chipRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<DragState | null>(null);
  const scrollerRef = useRef<HTMLElement | null>(null);
  const draggedRef = useRef(false);
  const flipRef = useRef<PendingFlip | null>(null);
  const varsRef = useRef<HTMLElement | null>(null);
  const optionsRef = useRef(options);
  optionsRef.current = options;

  const setVars = useCallback(
    (el: HTMLElement, vars: Partial<Record<DragVar, string>>) => {
      varsRef.current = el;
      for (const [name, value] of Object.entries(vars)) {
        el.style.setProperty(name, value);
      }
    },
    []
  );

  const clearVars = useCallback(() => {
    const el = varsRef.current;
    varsRef.current = null;
    if (!el) return;
    for (const name of DRAG_VARS) el.style.removeProperty(name);
  }, []);

  const apply = useCallback(() => {
    const d = dragRef.current;
    const grid = optionsRef.current.gridRef.current;
    if (!d || !d.started || !grid) return;
    const rect = grid.getBoundingClientRect();
    const cellWidth =
      (rect.width - (GRID_COLUMNS - 1) * ROW_GAP) / GRID_COLUMNS;
    let next: GridRect | null = null;
    const lastRow = offeredRows(optionsRef.current.placed, maxRows());

    if (d.kind === "new") {
      const spec = d.type ? widgetSpec(d.type) : null;
      if (!spec) return;
      const [w, h] = spec.sizes[0];
      const view = viewport(scrollerRef.current);
      const inside =
        d.x >= rect.left &&
        d.x <= rect.right &&
        d.y >= Math.max(rect.top, view.top) &&
        d.y <= Math.min(rect.bottom + DROP_EXTENSION, view.bottom);
      if (inside) {
        const fx = (d.x - rect.left + ROW_GAP / 2) / (cellWidth + ROW_GAP);
        const fy = (d.y - rect.top + ROW_GAP / 2) / (ROW_HEIGHT + ROW_GAP);
        next = {
          col: clamp(
            Math.floor(fx) + 1 - Math.floor((w - 1) / 2),
            1,
            GRID_COLUMNS - w + 1
          ),
          row: clamp(Math.floor(fy) + 1, 1, lastRow - h + 1),
          w,
          h,
        };
      }
    } else {
      const widget = optionsRef.current.placed.find((p) => p.id === d.id);
      if (!widget || !d.r0 || !d.el) return;
      const px = d.x - d.x0;
      const py = d.y - d.y0;
      const scrolled = (scrollerRef.current?.scrollTop ?? 0) - d.scroll0;
      if (d.kind === "move") {
        setVars(d.el, { "--dx": `${px}px`, "--dy": `${py + scrolled}px` });
        next = {
          w: widget.w,
          h: widget.h,
          col: clamp(
            Math.round((d.r0.left + px - rect.left) / (cellWidth + ROW_GAP)) +
              1,
            1,
            GRID_COLUMNS - widget.w + 1
          ),
          row: clamp(
            Math.round((d.r0.top + py - rect.top) / (ROW_HEIGHT + ROW_GAP)) + 1,
            1,
            lastRow - widget.h + 1
          ),
        };
      } else {
        const width = Math.max(
          cellWidth * MIN_RESIZE_WIDTH_RATIO,
          d.r0.width + px
        );
        const height = Math.max(
          ROW_HEIGHT * MIN_RESIZE_HEIGHT_RATIO,
          d.r0.height + py + scrolled
        );
        setVars(d.el, { "--rw": `${width}px`, "--rh": `${height}px` });
        const fw = (width + ROW_GAP) / (cellWidth + ROW_GAP);
        const fh = (height + ROW_GAP) / (ROW_HEIGHT + ROW_GAP);
        let best: readonly [number, number] | null = null;
        let bestDistance = Number.POSITIVE_INFINITY;
        for (const size of reachableSizes(widget)) {
          const distance = Math.abs(size[0] - fw) + Math.abs(size[1] - fh);
          if (distance < bestDistance) {
            bestDistance = distance;
            best = size;
          }
        }
        if (best) {
          next = { col: widget.col, row: widget.row, w: best[0], h: best[1] };
        }
      }
    }

    if (!sameRect(d.ghost, next)) {
      d.ghost = next ?? undefined;
      setGhost(next);
    }
  }, [setVars]);

  const canResizeFurther = useCallback((d: DragState, view: DOMRect) => {
    const { gridRef, placed } = optionsRef.current;
    const widget = placed.find((p) => p.id === d.id);
    if (!widget || !gridRef.current) return false;
    const { top } = gridRef.current.getBoundingClientRect();
    const heights = reachableSizes(widget).map(([, h]) => h);
    const bottomAt = (h: number) =>
      top + (widget.row - 1 + h) * (ROW_HEIGHT + ROW_GAP) - ROW_GAP;
    return d.speed > 0
      ? bottomAt(Math.max(...heights)) > view.bottom - SCROLL_EDGE
      : bottomAt(Math.min(...heights)) < view.top + SCROLL_EDGE;
  }, []);

  const autoScroll = useCallback(() => {
    const d = dragRef.current;
    const scroller = scrollerRef.current;
    if (!d || !scroller) return;
    const bounds = viewport(scroller);
    let speed = 0;
    if (d.x < bounds.left || d.x > bounds.right) {
      speed = 0;
    } else if (d.y < bounds.top + SCROLL_EDGE) {
      speed = -Math.ceil(
        (bounds.top + SCROLL_EDGE - d.y) / SCROLL_SPEED_DIVISOR
      );
    } else if (d.y > bounds.bottom - SCROLL_EDGE) {
      speed = Math.ceil(
        (d.y - (bounds.bottom - SCROLL_EDGE)) / SCROLL_SPEED_DIVISOR
      );
    }
    d.speed = Math.max(-MAX_SCROLL_SPEED, Math.min(MAX_SCROLL_SPEED, speed));
    if (d.speed && !d.raf) {
      let last: number | null = null;
      let rest = 0;
      const step = (now: number) => {
        if (
          dragRef.current !== d ||
          !d.speed ||
          (d.kind === "resize" && !canResizeFurther(d, bounds))
        ) {
          d.raf = 0;
          return;
        }
        const elapsed =
          last === null
            ? SCROLL_FRAME_MS
            : clamp(now - last, 0, MAX_SCROLL_ELAPSED_MS);
        last = now;
        const before = scroller.scrollTop;
        const wanted = (d.speed * elapsed) / SCROLL_FRAME_MS + rest;
        scroller.scrollTop = before + wanted;
        rest = clamp(before + wanted - scroller.scrollTop, -1, 1);
        apply();
        d.raf = requestAnimationFrame(step);
      };
      d.raf = requestAnimationFrame(step);
    }
  }, [apply, canResizeFurther]);

  const lean = useCallback(
    (d: DragState) => {
      const { el, r0 } = d;
      if (!el || !r0 || prefersReducedMotion()) return;
      setVars(el, {
        "--ox": `${d.x0 - r0.left}px`,
        "--oy": `${d.y0 - r0.top}px`,
      });
      const next = createLean(d.x);
      let last: number | null = null;
      const step = (now: number) => {
        if (dragRef.current !== d) return;
        d.tilt = next(d.x, last === null ? 0 : Math.max(0, now - last));
        last = now;
        setVars(el, { "--tilt": `${d.tilt.toFixed(2)}deg` });
        d.leanRaf = requestAnimationFrame(step);
      };
      d.leanRaf = requestAnimationFrame(step);
    },
    [setVars]
  );

  const finish = useCallback((d: DragState) => {
    dragRef.current = null;
    const { onMove, onResize, onDrop } = optionsRef.current;
    const rect = d.ghost;
    if (!d.started) return;
    window.setTimeout(() => {
      draggedRef.current = false;
    }, 0);
    if (d.kind === "new") {
      const id = rect && d.type ? onDrop(d.type, rect) : null;
      flipRef.current = id ? { id, from: null } : null;
    } else if (d.id) {
      const isMove = d.kind === "move";
      if (isMove) d.el?.style.setProperty("--tilt", "0deg");
      flipRef.current = {
        id: d.id,
        from: isMove && d.el ? d.el.getBoundingClientRect() : null,
        lean: d.r0 && {
          angle: d.tilt,
          x: d.x0 - d.r0.left,
          y: d.y0 - d.r0.top,
        },
      };
      const widget = optionsRef.current.placed.find((p) => p.id === d.id);
      const isElsewhere = rect && widget && !sameRect(widget, rect);
      if (isElsewhere && isMove) onMove(d.id, rect);
      else if (isElsewhere) onResize(d.id, rect);
    }
    setDrag(null);
    setGhost(null);
  }, []);

  const consumeFlip = useCallback(() => {
    const flip = flipRef.current;
    flipRef.current = null;
    clearVars();
    return flip;
  }, [clearVars]);

  const startDrag = useCallback(
    (event: ReactPointerEvent, info: DragInfo) => {
      const { enabled, gridRef, onDragStart } = optionsRef.current;
      if (!enabled || event.button !== 0) return;
      const scroller = scrollParent(gridRef.current);
      scrollerRef.current = scroller;
      const d: DragState = {
        ...info,
        x0: event.clientX,
        y0: event.clientY,
        x: event.clientX,
        y: event.clientY,
        started: false,
        ended: false,
        scroll0: scroller.scrollTop,
        speed: 0,
        raf: 0,
        frame: 0,
        leanRaf: 0,
        tilt: 0,
      };
      if (info.kind !== "new") {
        const el = gridRef.current?.querySelector<HTMLElement>(
          `[data-wid="${info.id}"]`
        );
        if (!el) return;
        d.el = el;
        d.r0 = el.getBoundingClientRect();
      }
      if (info.kind === "resize") event.stopPropagation();
      dragRef.current = d;
      const allowTextSelection = blockTextSelection();

      const move = (ev: PointerEvent) => {
        if (d.started && ev.buttons === 0) {
          up();
          return;
        }
        d.x = ev.clientX;
        d.y = ev.clientY;
        if (!d.started) {
          if (Math.abs(d.x - d.x0) + Math.abs(d.y - d.y0) < DRAG_THRESHOLD) {
            return;
          }
          d.started = true;
          draggedRef.current = true;
          wakeKnock();
          const widget = optionsRef.current.placed.find((p) => p.id === d.id);
          if (info.kind !== "new" && d.r0 && d.el) {
            setVars(d.el, {
              "--dx": "0px",
              "--dy": "0px",
              "--rw": `${d.r0.width}px`,
              "--rh": `${d.r0.height}px`,
            });
          }
          if (info.kind !== "new" && widget) {
            d.ghost = {
              col: widget.col,
              row: widget.row,
              w: widget.w,
              h: widget.h,
            };
            setGhost(d.ghost);
          }
          if (info.kind === "move") lean(d);
          setDrag(info);
          onDragStart(info);
        }
        if (chipRef.current) {
          chipRef.current.style.transform = `translate(${d.x + 14}px, ${d.y + 12}px)`;
        }
        if (d.frame) return;
        d.frame = requestAnimationFrame(() => {
          d.frame = 0;
          if (dragRef.current !== d) return;
          apply();
          autoScroll();
        });
      };

      const up = () => {
        if (d.ended) return;
        d.ended = true;
        allowTextSelection();
        window.removeEventListener("pointermove", move);
        window.removeEventListener("scroll", apply, true);
        window.removeEventListener("pointerup", up);
        window.removeEventListener("pointercancel", up);
        window.removeEventListener("blur", up);
        window.removeEventListener("mouseup", up);
        window.removeEventListener("pointerdown", up, true);
        if (d.raf) cancelAnimationFrame(d.raf);
        d.raf = 0;
        cancelAnimationFrame(d.leanRaf);
        if (d.frame) {
          cancelAnimationFrame(d.frame);
          d.frame = 0;
          apply();
        }
        d.speed = 0;
        finish(d);
      };

      window.addEventListener("pointermove", move);
      window.addEventListener("scroll", apply, true);
      window.addEventListener("pointerup", up);
      window.addEventListener("pointercancel", up);
      window.addEventListener("blur", up);
      window.addEventListener("mouseup", up);
      window.setTimeout(() => {
        if (!d.ended) window.addEventListener("pointerdown", up, true);
      }, 0);
    },
    [apply, autoScroll, finish, lean, setVars]
  );

  return { drag, ghost, chipRef, draggedRef, startDrag, consumeFlip };
}

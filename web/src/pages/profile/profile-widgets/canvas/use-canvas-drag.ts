import {
  useCallback,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from "react";
import {
  GRID_COLUMNS,
  type GridRect,
  type PlacedWidget,
} from "../layout/grid-model";
import type { WidgetType } from "../layout/layout-document";
import { maxRows } from "../layout/layout-rules";
import { widgetSpec } from "../registry/widget-registry";
import {
  DRAG_THRESHOLD,
  DROP_EXTENSION,
  MAX_SCROLL_SPEED,
  MIN_RESIZE_HEIGHT_RATIO,
  MIN_RESIZE_WIDTH_RATIO,
  ROW_GAP,
  ROW_HEIGHT,
  SCROLL_EDGE,
  SCROLL_SPEED_DIVISOR,
} from "./canvas-constants";
import type { PendingFlip } from "./drop-motion";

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

function viewport(scroller: HTMLElement | null): DOMRect {
  if (!scroller || scroller === document.scrollingElement) {
    return new DOMRect(0, 0, window.innerWidth, window.innerHeight);
  }
  return scroller.getBoundingClientRect();
}

function scrollParent(el: HTMLElement | null): HTMLElement {
  let node = el?.parentElement ?? null;
  while (node) {
    const { overflowY } = getComputedStyle(node);
    if (
      (overflowY === "auto" || overflowY === "scroll") &&
      node.scrollHeight > node.clientHeight
    ) {
      return node;
    }
    node = node.parentElement;
  }
  return (document.scrollingElement as HTMLElement) ?? document.body;
}

const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value));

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
    (el: HTMLElement, dx: number, dy: number, w?: number, h?: number) => {
      varsRef.current = el;
      el.style.setProperty("--dx", `${dx}px`);
      el.style.setProperty("--dy", `${dy}px`);
      if (w !== undefined && h !== undefined) {
        el.style.setProperty("--rw", `${w}px`);
        el.style.setProperty("--rh", `${h}px`);
      }
    },
    []
  );

  const clearVars = useCallback(() => {
    const el = varsRef.current;
    varsRef.current = null;
    if (!el) return;
    for (const name of ["--dx", "--dy", "--rw", "--rh"]) {
      el.style.removeProperty(name);
    }
  }, []);

  const apply = useCallback(() => {
    const d = dragRef.current;
    const grid = optionsRef.current.gridRef.current;
    if (!d || !d.started || !grid) return;
    const rect = grid.getBoundingClientRect();
    const cellWidth =
      (rect.width - (GRID_COLUMNS - 1) * ROW_GAP) / GRID_COLUMNS;
    let next: GridRect | null = null;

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
          row: clamp(Math.floor(fy) + 1, 1, maxRows() - h + 1),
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
        setVars(d.el, px, py + scrolled);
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
            maxRows() - widget.h + 1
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
        setVars(d.el, 0, 0, width, height);
        const fw = (width + ROW_GAP) / (cellWidth + ROW_GAP);
        const fh = (height + ROW_GAP) / (ROW_HEIGHT + ROW_GAP);
        let best: readonly [number, number] | null = null;
        let bestDistance = Number.POSITIVE_INFINITY;
        for (const size of widgetSpec(widget.type as WidgetType).sizes) {
          if (
            widget.col + size[0] - 1 > GRID_COLUMNS ||
            widget.row + size[1] - 1 > maxRows()
          ) {
            continue;
          }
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
      const step = () => {
        if (dragRef.current !== d || !d.speed) {
          d.raf = 0;
          return;
        }
        scroller.scrollTop += d.speed;
        apply();
        d.raf = requestAnimationFrame(step);
      };
      d.raf = requestAnimationFrame(step);
    }
  }, [apply]);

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
      flipRef.current = {
        id: d.id,
        from: d.kind === "move" && d.el ? d.el.getBoundingClientRect() : null,
      };
      if (rect && d.kind === "move") onMove(d.id, rect);
      else if (rect && d.kind === "resize") onResize(d.id, rect);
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
          const widget = optionsRef.current.placed.find((p) => p.id === d.id);
          if (info.kind !== "new" && d.r0 && d.el) {
            setVars(d.el, 0, 0, d.r0.width, d.r0.height);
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
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        window.removeEventListener("pointercancel", up);
        window.removeEventListener("blur", up);
        window.removeEventListener("mouseup", up);
        window.removeEventListener("pointerdown", up, true);
        if (d.raf) cancelAnimationFrame(d.raf);
        d.raf = 0;
        if (d.frame) {
          cancelAnimationFrame(d.frame);
          d.frame = 0;
          apply();
        }
        d.speed = 0;
        finish(d);
      };

      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
      window.addEventListener("pointercancel", up);
      window.addEventListener("blur", up);
      window.addEventListener("mouseup", up);
      window.setTimeout(() => {
        if (!d.ended) window.addEventListener("pointerdown", up, true);
      }, 0);
    },
    [apply, autoScroll, finish, setVars]
  );

  return { drag, ghost, chipRef, draggedRef, startDrag, consumeFlip };
}

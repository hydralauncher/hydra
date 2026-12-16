import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import {
  CheckIcon,
  PencilIcon,
  PlusIcon,
  SearchIcon,
  TrashIcon,
  XIcon,
} from "@primer/octicons-react";
import {
  GRID_COLUMNS,
  clampToGrid,
  firstFit,
  fits,
  nearestFree,
  occupied,
  overlaps,
  readingOrder,
  resolveOverlaps,
  sizeLabel,
  usedRows,
  type GridRect,
  type PlacedWidget,
} from "./grid-model";
import {
  MiniPreview,
  WIDGET_TYPES,
  widgetType,
  type WidgetCategory,
} from "./widget-catalog";
import { useWidgetLayout } from "./use-widget-layout";
import "./profile-widgets.scss";

const ROW_HEIGHT = 168;
const ROW_HEIGHT_NARROW = 148;
const GAP = 16;
const GAP_NARROW = 12;
const PAD = 24;
const PAD_NARROW = 16;
const NARROW_QUERY = "(max-width: 720px)";
const DRAG_THRESHOLD = 5;
const EDGE = 72;
const TOAST_MS = 5000;

type Panel = "lib" | "edit";
type Category = "all" | WidgetCategory;
type DragKind = "move" | "resize" | "new";

interface DragState {
  kind: DragKind;
  id?: string;
  type?: string;
  x0: number;
  y0: number;
  x: number;
  y: number;
  started: boolean;
  ended: boolean;
  scroll0: number;
  speed: number;
  raf: number;
  el?: HTMLElement;
  r0?: DOMRect;
  ghost?: GridRect;
}

interface Toast {
  text: string;
  undo: boolean;
}

interface Pending extends GridRect {
  type: string;
}

const CATEGORIES: readonly Category[] = ["all", "profile", "stats"];

function useNarrow() {
  const [narrow, setNarrow] = useState(
    () => window.matchMedia?.(NARROW_QUERY).matches ?? false
  );
  useEffect(() => {
    const query = window.matchMedia?.(NARROW_QUERY);
    if (!query) return;
    const change = () => setNarrow(query.matches);
    query.addEventListener("change", change);
    return () => query.removeEventListener("change", change);
  }, []);
  return narrow;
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

const reducedMotion = () =>
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

const gridArea = (rect: GridRect): CSSProperties => ({
  gridColumn: `${rect.col} / span ${rect.w}`,
  gridRow: `${rect.row} / span ${rect.h}`,
});

export interface WidgetBoardProps {
  userId: string;
  owner: boolean;
  editing: boolean;
  onEditingChange: (editing: boolean) => void;
  panelHost: HTMLElement | null;
}

export function WidgetBoard({
  userId,
  owner,
  editing: editingProp,
  onEditingChange,
  panelHost,
}: Readonly<WidgetBoardProps>) {
  const { t } = useTranslation("user_profile");
  const narrow = useNarrow();
  const editing = owner && editingProp;
  const { widgets, commit, undo, redo, canUndo, canRedo } =
    useWidgetLayout(userId);

  const [panel, setPanel] = useState<Panel | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [target, setTarget] = useState<{ col: number; row: number } | null>(
    null
  );
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<Category>("all");
  const [drag, setDrag] = useState<{ kind: DragKind; id?: string } | null>(
    null
  );
  const [ghost, setGhost] = useState<GridRect | null>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [toast, setToast] = useState<Toast | null>(null);
  const [newId, setNewId] = useState<string | null>(null);
  const [chip, setChip] = useState<string | null>(null);

  const gridRef = useRef<HTMLDivElement>(null);
  const chipRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<DragState | null>(null);
  const scrollRef = useRef<HTMLElement | null>(null);
  const flipRef = useRef<{ id: string; r1: DOMRect | null } | null>(null);
  const scrollToRef = useRef<string | null>(null);
  const noClickRef = useRef(false);
  const toastTimer = useRef<number | undefined>(undefined);
  const widgetsRef = useRef(widgets);
  widgetsRef.current = widgets;
  const pendingRef = useRef(pending);
  pendingRef.current = pending;

  const name = useCallback((type: string) => t(`widget_${type}_name`), [t]);

  const say = useCallback((next: Toast | null) => {
    window.clearTimeout(toastTimer.current);
    setToast(next);
    if (next) {
      toastTimer.current = window.setTimeout(() => setToast(null), TOAST_MS);
    }
  }, []);

  useEffect(() => () => window.clearTimeout(toastTimer.current), []);

  useEffect(() => {
    if (editing) {
      setPanel(narrow ? null : "lib");
    } else {
      setPanel(null);
      setSelected(null);
      setTarget(null);
      setPending(null);
      setGhost(null);
      setDrag(null);
    }
  }, [editing, narrow]);

  useEffect(() => {
    if (!newId) return;
    const timer = window.setTimeout(() => setNewId(null), 700);
    return () => window.clearTimeout(timer);
  }, [newId]);

  const add = useCallback(
    (type: string, at?: { col: number; row: number } | null) => {
      const spec = widgetType(type);
      if (!spec) return;
      const current = widgetsRef.current;
      const spot = at ?? target;
      let size = spec.sizes[0];
      let pos: { col: number; row: number } | null = null;
      if (spot) {
        const fit = spec.sizes.find(([w, h]) =>
          fits(current, { ...spot, w, h })
        );
        if (fit) {
          size = fit;
          pos = spot;
        }
      }
      pos ??= firstFit(current, size[0], size[1]);
      const widget: PlacedWidget = {
        id: `${type}-${Date.now()}`,
        type,
        w: size[0],
        h: size[1],
        ...pos,
      };
      scrollToRef.current = widget.id;
      commit([...current, widget]);
      setSelected(narrow ? null : widget.id);
      setTarget(null);
      setNewId(widget.id);
      say({ text: t("widget_added", { name: name(type) }), undo: true });
    },
    [commit, name, narrow, say, t, target]
  );

  const remove = useCallback(
    (id: string) => {
      const current = widgetsRef.current;
      const widget = current.find((w) => w.id === id);
      if (!widget) return;
      commit(current.filter((w) => w.id !== id));
      if (selected === id) {
        setSelected(null);
        if (panel === "edit") setPanel(narrow ? null : "lib");
      }
      say({
        text: t("widget_removed", { name: name(widget.type) }),
        undo: true,
      });
    },
    [commit, name, narrow, panel, say, selected, t]
  );

  const update = useCallback(
    (id: string, patch: Partial<GridRect>) => {
      const current = widgetsRef.current;
      const widget = current.find((w) => w.id === id);
      if (!widget) return;
      const next = clampToGrid({ ...widget, ...patch });
      if (
        next.col === widget.col &&
        next.row === widget.row &&
        next.w === widget.w &&
        next.h === widget.h
      ) {
        return;
      }
      scrollToRef.current = id;
      commit(current.map((w) => (w.id === id ? { ...w, ...next } : w)));
    },
    [commit]
  );

  const nudge = useCallback(
    (id: string, dx: number, dy: number) => {
      const widget = widgetsRef.current.find((w) => w.id === id);
      if (widget) update(id, { col: widget.col + dx, row: widget.row + dy });
    },
    [update]
  );

  const moveToFree = useCallback(
    (id: string) => {
      const current = widgetsRef.current;
      const widget = current.find((w) => w.id === id);
      if (!widget) return;
      const others = current.filter((w) => w.id !== id);
      update(id, nearestFree(others, widget));
    },
    [update]
  );

  const fixAll = useCallback(() => {
    const result = resolveOverlaps(widgetsRef.current);
    if (!result.moved) return;
    commit(result.widgets);
    say({ text: t("widgets_fixed", { count: result.moved }), undo: true });
  }, [commit, say, t]);

  const done = useCallback(() => {
    const result = resolveOverlaps(widgetsRef.current);
    onEditingChange(false);
    if (result.moved) {
      commit(result.widgets);
      say({
        text: t("widgets_saved_fixed", { count: result.moved }),
        undo: true,
      });
    } else {
      say(null);
    }
  }, [commit, onEditingChange, say, t]);

  const geometry = useCallback(() => {
    const grid = gridRef.current;
    if (!grid) return null;
    const rect = grid.getBoundingClientRect();
    const pad = narrow ? PAD_NARROW : PAD;
    const gap = narrow ? GAP_NARROW : GAP;
    const rowHeight = narrow ? ROW_HEIGHT_NARROW : ROW_HEIGHT;
    const columns = narrow ? 1 : GRID_COLUMNS;
    return {
      rect,
      pad,
      gap,
      rowHeight,
      cellWidth: (rect.width - 2 * pad - (columns - 1) * gap) / columns,
    };
  }, [narrow]);

  const setVars = useCallback(
    (dx: number, dy: number, w?: number, h?: number) => {
      const grid = gridRef.current;
      if (!grid) return;
      grid.style.setProperty("--dx", `${dx}px`);
      grid.style.setProperty("--dy", `${dy}px`);
      if (w !== undefined && h !== undefined) {
        grid.style.setProperty("--rw", `${w}px`);
        grid.style.setProperty("--rh", `${h}px`);
      }
    },
    []
  );

  const clearVars = useCallback(() => {
    const grid = gridRef.current;
    if (!grid) return;
    ["--dx", "--dy", "--rw", "--rh"].forEach((p) =>
      grid.style.removeProperty(p)
    );
  }, []);

  const dragApply = useCallback(() => {
    const d = dragRef.current;
    const g = geometry();
    if (!d || !d.started || !g) return;
    const current = widgetsRef.current;

    if (d.kind === "new") {
      const spec = d.type ? widgetType(d.type) : undefined;
      if (!spec) return;
      const [w, h] = spec.sizes[0];
      const scroller = scrollRef.current?.getBoundingClientRect() ?? g.rect;
      const inside =
        d.x >= g.rect.left &&
        d.x <= g.rect.right &&
        d.y >= Math.max(g.rect.top, scroller.top) &&
        d.y <= Math.min(g.rect.bottom + 400, scroller.bottom);
      const fx =
        (d.x - g.rect.left - g.pad + g.gap / 2) / (g.cellWidth + g.gap);
      const fy = (d.y - g.rect.top - g.pad + g.gap / 2) / (g.rowHeight + g.gap);
      const next: Pending | null = inside
        ? {
            type: spec.id,
            ...clampToGrid({
              col: Math.floor(fx) + 1 - Math.floor((w - 1) / 2),
              row: Math.floor(fy) + 1,
              w,
              h,
            }),
          }
        : null;
      const prev = pendingRef.current;
      if (
        !next !== !prev ||
        (next && prev && (next.col !== prev.col || next.row !== prev.row))
      ) {
        pendingRef.current = next;
        setPending(next);
      }
      return;
    }

    const widget = current.find((w) => w.id === d.id);
    if (!widget || !d.r0) return;
    const px = d.x - d.x0;
    const py = d.y - d.y0;
    const scrolled = (scrollRef.current?.scrollTop ?? 0) - d.scroll0;
    let next: GridRect;
    if (d.kind === "move") {
      setVars(px, py + scrolled);
      next = clampToGrid({
        w: widget.w,
        h: widget.h,
        col:
          Math.round(
            (d.r0.left + px - g.rect.left - g.pad) / (g.cellWidth + g.gap)
          ) + 1,
        row:
          Math.round(
            (d.r0.top + py + scrolled - g.rect.top - g.pad) /
              (g.rowHeight + g.gap)
          ) + 1,
      });
    } else {
      const width = Math.max(g.cellWidth * 0.6, d.r0.width + px);
      const height = Math.max(g.rowHeight * 0.5, d.r0.height + py + scrolled);
      setVars(0, 0, width, height);
      const fw = (width + g.gap) / (g.cellWidth + g.gap);
      const fh = (height + g.gap) / (g.rowHeight + g.gap);
      let best: readonly [number, number] | null = null;
      let bestDistance = Number.POSITIVE_INFINITY;
      for (const size of widgetType(widget.type)?.sizes ?? []) {
        if (widget.col + size[0] - 1 > GRID_COLUMNS) continue;
        const distance = Math.abs(size[0] - fw) + Math.abs(size[1] - fh);
        if (distance < bestDistance) {
          bestDistance = distance;
          best = size;
        }
      }
      if (!best) return;
      next = { col: widget.col, row: widget.row, w: best[0], h: best[1] };
    }
    const prev = d.ghost;
    if (
      !prev ||
      prev.col !== next.col ||
      prev.row !== next.row ||
      prev.w !== next.w ||
      prev.h !== next.h
    ) {
      d.ghost = next;
      setGhost(next);
    }
  }, [geometry, setVars]);

  const autoScroll = useCallback(() => {
    const d = dragRef.current;
    const scroller = scrollRef.current;
    if (!d || !scroller) return;
    const isRoot = scroller === document.scrollingElement;
    const r = isRoot
      ? new DOMRect(0, 0, window.innerWidth, window.innerHeight)
      : scroller.getBoundingClientRect();
    let speed = 0;
    if (d.x >= r.left && d.x <= r.right) {
      if (d.y < r.top + EDGE) speed = -Math.ceil((r.top + EDGE - d.y) / 3);
      else if (d.y > r.bottom - EDGE)
        speed = Math.ceil((d.y - (r.bottom - EDGE)) / 3);
    }
    d.speed = Math.max(-28, Math.min(28, speed));
    if (d.speed && !d.raf) {
      const step = () => {
        if (dragRef.current !== d || !d.speed) {
          d.raf = 0;
          return;
        }
        scroller.scrollTop += d.speed;
        dragApply();
        d.raf = requestAnimationFrame(step);
      };
      d.raf = requestAnimationFrame(step);
    }
  }, [dragApply]);

  const dragEnd = useCallback(
    (d: DragState) => {
      dragRef.current = null;
      if (!d.started) return;
      window.setTimeout(() => {
        noClickRef.current = false;
      }, 0);
      const current = widgetsRef.current;

      if (d.kind === "new") {
        const p = pendingRef.current;
        setDrag(null);
        setChip(null);
        setPending(null);
        pendingRef.current = null;
        if (!p) return;
        const widget: PlacedWidget = { id: `${p.type}-${Date.now()}`, ...p };
        flipRef.current = { id: widget.id, r1: null };
        commit([...current, widget]);
        setSelected(widget.id);
        setNewId(widget.id);
        setTarget(null);
        say({ text: t("widget_added", { name: name(p.type) }), undo: true });
        return;
      }

      const g = d.ghost;
      const widget = current.find((w) => w.id === d.id);
      const changed = Boolean(
        widget &&
        g &&
        (g.col !== widget.col ||
          g.row !== widget.row ||
          g.w !== widget.w ||
          g.h !== widget.h)
      );
      flipRef.current = {
        id: d.id!,
        r1: d.kind === "move" && d.el ? d.el.getBoundingClientRect() : null,
      };
      setDrag(null);
      setGhost(null);
      if (changed && g) {
        commit(current.map((w) => (w.id === d.id ? { ...w, ...g } : w)));
      }
    },
    [commit, name, say, t]
  );

  const startDrag = useCallback(
    (
      event: ReactPointerEvent,
      kind: DragKind,
      info: { id?: string; type?: string }
    ) => {
      if (narrow || event.button !== 0) return;
      const scroller = scrollParent(gridRef.current);
      scrollRef.current = scroller;
      const d: DragState = {
        kind,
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
      };
      if (kind !== "new") {
        const el = gridRef.current?.querySelector<HTMLElement>(
          `[data-wid="${info.id}"]`
        );
        if (!el) return;
        d.el = el;
        d.r0 = el.getBoundingClientRect();
      }
      if (kind === "resize") event.stopPropagation();
      dragRef.current = d;

      const move = (ev: PointerEvent) => {
        if (d.started && ev.buttons === 0) return up();
        d.x = ev.clientX;
        d.y = ev.clientY;
        if (!d.started) {
          if (Math.abs(d.x - d.x0) + Math.abs(d.y - d.y0) < DRAG_THRESHOLD)
            return;
          d.started = true;
          noClickRef.current = true;
          if (kind === "new") {
            setDrag({ kind });
            setChip(d.type ?? null);
            setSelected(null);
          } else {
            const widget = widgetsRef.current.find((w) => w.id === d.id);
            if (!widget || !d.r0) return;
            d.ghost = {
              col: widget.col,
              row: widget.row,
              w: widget.w,
              h: widget.h,
            };
            setVars(0, 0, d.r0.width, d.r0.height);
            setDrag({ kind, id: d.id });
            setSelected(d.id ?? null);
            setNewId(null);
            setGhost(d.ghost);
          }
        }
        if (chipRef.current) {
          chipRef.current.style.transform = `translate(${d.x + 14}px, ${d.y + 12}px)`;
        }
        dragApply();
        autoScroll();
      };

      const up = () => {
        if (d.ended) return;
        d.ended = true;
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        window.removeEventListener("pointercancel", up);
        window.removeEventListener("mouseup", up);
        window.removeEventListener("blur", up);
        window.removeEventListener("pointerdown", up, true);
        if (d.raf) cancelAnimationFrame(d.raf);
        d.raf = 0;
        d.speed = 0;
        dragEnd(d);
      };

      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
      window.addEventListener("pointercancel", up);
      window.addEventListener("mouseup", up);
      window.addEventListener("blur", up);
      window.setTimeout(() => {
        if (!d.ended) window.addEventListener("pointerdown", up, true);
      }, 0);
    },
    [autoScroll, dragApply, dragEnd, narrow, setVars]
  );

  const thud = useCallback((id: string, delay: number) => {
    const grid = gridRef.current;
    if (!grid || reducedMotion()) return;
    window.setTimeout(() => {
      const me = grid.querySelector<HTMLElement>(`[data-wid="${id}"]`);
      if (!me) return;
      const r = me.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      dust(grid, me);
      grid.querySelectorAll<HTMLElement>("article[data-wid]").forEach((el) => {
        if (el === me) return;
        const b = el.getBoundingClientRect();
        const bx = b.left + b.width / 2;
        const distance = Math.hypot(bx - cx, b.top + b.height / 2 - cy);
        if (distance > 1400) return;
        const k = Math.max(0.25, 1 - distance / 1400);
        const y = 3.2 * k;
        const x = (bx < cx ? -1 : 1) * 0.9 * k;
        el.animate(
          [
            { transform: "none" },
            { transform: `translate(${x}px, ${-y}px)`, offset: 0.3 },
            {
              transform: `translate(${-x * 0.5}px, ${y * 0.45}px)`,
              offset: 0.6,
            },
            {
              transform: `translate(${x * 0.2}px, ${-y * 0.15}px)`,
              offset: 0.82,
            },
            { transform: "none" },
          ],
          {
            duration: 340,
            delay: Math.round(distance / 4.5),
            easing: "ease-out",
          }
        );
      });
    }, delay);
  }, []);

  useLayoutEffect(() => {
    const flip = flipRef.current;
    const grid = gridRef.current;
    if (flip && grid && !drag) {
      flipRef.current = null;
      clearVars();
      const el = grid.querySelector<HTMLElement>(`[data-wid="${flip.id}"]`);
      if (el && flip.r1) {
        const r2 = el.getBoundingClientRect();
        const fx = flip.r1.left - r2.left;
        const fy = flip.r1.top - r2.top;
        if (Math.abs(fx) + Math.abs(fy) > 1) {
          const ease =
            "translate .3s cubic-bezier(.22,1,.36,1), box-shadow .3s cubic-bezier(.22,1,.36,1), border-color .15s ease";
          el.style.transition = ease;
          el.style.transform = `translate(${fx}px, ${fy}px) scale(1.03)`;
          void el.offsetWidth;
          el.style.transition = `transform .2s cubic-bezier(.55,0,.85,.45), ${ease}`;
          el.style.transform = "";
          window.setTimeout(() => {
            el.style.transition = "";
          }, 320);
          thud(flip.id, 195);
        } else {
          slam(el);
          thud(flip.id, 130);
        }
      } else if (el) {
        slam(el);
        thud(flip.id, 130);
      }
    }
    const scrollTo = scrollToRef.current;
    if (scrollTo && grid) {
      scrollToRef.current = null;
      grid
        .querySelector(`[data-wid="${scrollTo}"]`)
        ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  });

  useEffect(() => {
    if (!editing || narrow) return;
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA")) return;
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key;
      if (mod && (key === "z" || key === "Z")) {
        e.preventDefault();
        say(null);
        if (e.shiftKey) redo();
        else undo();
        return;
      }
      if (mod && (key === "y" || key === "Y")) {
        e.preventDefault();
        say(null);
        redo();
        return;
      }
      if (!selected) return;
      const arrows: Record<string, [number, number]> = {
        ArrowLeft: [-1, 0],
        ArrowRight: [1, 0],
        ArrowUp: [0, -1],
        ArrowDown: [0, 1],
      };
      const step = arrows[key];
      if (step) {
        e.preventDefault();
        nudge(selected, step[0], step[1]);
        return;
      }
      if (key === "Delete" || key === "Backspace") {
        e.preventDefault();
        remove(selected);
        return;
      }
      if (key === "Escape") {
        setSelected(null);
        setPanel((p) => (p === "edit" ? "lib" : p));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [editing, narrow, nudge, redo, remove, say, selected, undo]);

  const bad = useMemo(
    () =>
      overlaps(
        pending ? [...widgets, { id: "__pending", ...pending }] : widgets
      ),
    [pending, widgets]
  );
  const badCount = Object.keys(bad).filter((k) => k !== "__pending").length;
  const used = usedRows(widgets);

  const cells = useMemo(() => {
    if (!editing || narrow) return [];
    const rows = Math.max(used + 2, 4);
    const taken = occupied(widgets);
    const list: { col: number; row: number }[] = [];
    for (let row = 1; row <= rows; row++) {
      for (let col = 1; col <= GRID_COLUMNS; col++) {
        if (!taken.has(`${col},${row}`)) list.push({ col, row });
      }
    }
    return list;
  }, [editing, narrow, used, widgets]);

  const dragged = drag?.id ? widgets.find((w) => w.id === drag.id) : undefined;
  const footprint: Pending | null =
    pending ?? (dragged && ghost ? { type: dragged.type, ...ghost } : null);
  const footprintBad = footprint
    ? !fits(widgets, footprint, dragged?.id)
    : false;
  let footprintLabel = "";
  if (footprint && !(dragged && drag?.kind === "resize")) {
    const size = sizeLabel(footprint.w, footprint.h);
    const body = dragged ? size : `${name(footprint.type)} · ${size}`;
    footprintLabel = footprintBad ? `${t("widget_overlaps")} · ${body}` : body;
  }

  const ordered = narrow ? readingOrder(widgets) : widgets;
  const selectedWidget = widgets.find((w) => w.id === selected);
  const onProfile = new Set(widgets.map((w) => w.type));

  const rootClass = [
    "pw-board",
    narrow ? "pw-board--narrow" : "",
    editing ? "pw-board--editing" : "",
    drag?.kind === "resize" ? "pw-board--resize" : drag ? "pw-board--drag" : "",
  ]
    .filter(Boolean)
    .join(" ");

  const search = query.trim().toLowerCase();
  const groups = (["profile", "stats"] as const)
    .filter((group) => category === "all" || category === group)
    .map((group) => ({
      group,
      items: WIDGET_TYPES.filter(
        (type) =>
          type.category === group &&
          (!search ||
            `${name(type.id)} ${t(`widget_${type.id}_desc`)}`
              .toLowerCase()
              .includes(search))
      ),
    }))
    .filter((g) => g.items.length > 0);

  const openEdit = (id: string) => {
    setSelected(id);
    setPanel("edit");
    setTarget(null);
  };

  const libraryPanel = (
    <section className="pw-pn" aria-label={t("widgets_panel_title")}>
      <div className="pw-pn__h">
        <div className="pw-pn__ht">
          <h2 className="pw-pn__t">{t("widgets_panel_title")}</h2>
          <p className="pw-pn__s">{t("widgets_panel_subtitle")}</p>
        </div>
        <button
          type="button"
          className="pw-btn pw-btn--icon pw-xb"
          onClick={() => {
            setPanel(null);
            setSelected(null);
            setTarget(null);
          }}
          aria-label={t("widgets_close_panel")}
          title={t("widgets_close_panel")}
        >
          <XIcon size={16} />
        </button>
      </div>
      <div className="pw-pn__b">
        {target && (
          <div className="pw-tgt">
            <PlusIcon size={16} />
            {t("widget_adds_at", { row: target.row, col: target.col })}
            <button type="button" onClick={() => setTarget(null)}>
              {t("widget_anywhere")}
            </button>
          </div>
        )}
        <label className="pw-srch">
          <SearchIcon size={16} />
          <input
            type="text"
            placeholder={t("widgets_search")}
            aria-label={t("widgets_search")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <div className="pw-seg" role="tablist">
          {CATEGORIES.map((c) => (
            <button
              key={c}
              type="button"
              role="tab"
              className={category === c ? "on" : ""}
              aria-selected={category === c}
              onClick={() => setCategory(c)}
            >
              {t(`widget_category_${c}`)}
            </button>
          ))}
        </div>
        {groups.map(({ group, items }) => (
          <div key={group}>
            <div className="pw-grp">
              <h3>{t(`widget_category_${group}`)}</h3>
              <span className="pw-cnt">{items.length}</span>
            </div>
            <div className="pw-tiles">
              {items.map((type) => {
                const added = type.one && onProfile.has(type.id);
                return (
                  <button
                    key={type.id}
                    type="button"
                    className={`pw-pi${added ? " pw-pi--off" : ""}`}
                    aria-disabled={added}
                    title={added ? "" : t("widgets_panel_subtitle")}
                    onPointerDown={(e) => {
                      if (!added) startDrag(e, "new", { type: type.id });
                    }}
                    onClick={() => {
                      if (added || noClickRef.current) return;
                      add(type.id);
                    }}
                  >
                    <MiniPreview type={type} />
                    <span className="pw-pi__t">
                      <b>{name(type.id)}</b>
                      <span>{t(`widget_${type.id}_desc`)}</span>
                    </span>
                    <em
                      className={`pw-tag${added ? " pw-tag--on pw-tag--ic" : ""}`}
                      title={added ? t("widget_on_profile") : ""}
                    >
                      {added ? (
                        <CheckIcon size={12} />
                      ) : (
                        type.sizes.map(([w, h]) => sizeLabel(w, h)).join(" · ")
                      )}
                    </em>
                  </button>
                );
              })}
            </div>
          </div>
        ))}
        {groups.length === 0 && (
          <p className="pw-empty">{t("widgets_no_results", { query })}</p>
        )}
      </div>
      {!narrow && <div className="pw-tip">{t("widgets_tip")}</div>}
    </section>
  );

  const editPanel = selectedWidget
    ? (() => {
        const spec = widgetType(selectedWidget.type)!;
        const overlapping = bad[selectedWidget.id];
        return (
          <section className="pw-pn" aria-label={t("widget_settings_title")}>
            <div className="pw-pn__h">
              <div className="pw-pn__ht">
                <h2 className="pw-pn__t">{t("widget_settings_title")}</h2>
                <p className="pw-pn__s">{t("widget_settings_subtitle")}</p>
              </div>
              <button
                type="button"
                className="pw-btn pw-btn--icon pw-xb"
                onClick={() => {
                  setPanel(null);
                  setSelected(null);
                }}
                aria-label={t("widgets_close_panel")}
                title={t("widgets_close_panel")}
              >
                <XIcon size={16} />
              </button>
            </div>
            <div className="pw-pn__b">
              <button
                type="button"
                className="pw-back"
                onClick={() => {
                  setSelected(null);
                  setPanel("lib");
                }}
              >
                <svg className="pw-ics" viewBox="0 0 16 16" aria-hidden="true">
                  <path d="m10 3.5-4.5 4.5 4.5 4.5" />
                </svg>
                {t("widgets_all")}
              </button>
              <div className="pw-ws">
                <div className="pw-ws__hd">
                  <span className="pw-ws__mini">
                    <MiniPreview type={spec} />
                  </span>
                  <div className="pw-ws__tx">
                    <h3 className="pw-ws__n">{name(spec.id)}</h3>
                    <p className="pw-ws__d">{t(`widget_${spec.id}_desc`)}</p>
                  </div>
                </div>
                {overlapping && (
                  <div className="pw-warn" role="alert">
                    <span>
                      <b>
                        {t("widget_overlaps_with", {
                          names: [...overlapping]
                            .map((id) => widgets.find((w) => w.id === id))
                            .filter(Boolean)
                            .map((w) => name(w!.type))
                            .join(", "),
                        })}
                      </b>{" "}
                      {t("widget_overlaps_hint")}
                    </span>
                    <button
                      type="button"
                      className="pw-btn pw-btn--sm"
                      onClick={() => moveToFree(selectedWidget.id)}
                    >
                      {t("widget_move_free")}
                    </button>
                  </div>
                )}
                <div className="pw-fl">
                  <span>{t("widget_size")}</span>
                  <div className="pw-szs" role="radiogroup">
                    {spec.sizes.map(([w, h]) => {
                      const on =
                        selectedWidget.w === w && selectedWidget.h === h;
                      return (
                        <button
                          key={`${w}x${h}`}
                          type="button"
                          role="radio"
                          aria-checked={on}
                          className={`pw-sz${on ? " pw-sz--on" : ""}`}
                          onClick={() =>
                            update(selectedWidget.id, {
                              w,
                              h,
                              col: Math.min(
                                selectedWidget.col,
                                GRID_COLUMNS - w + 1
                              ),
                            })
                          }
                        >
                          <i aria-hidden="true">
                            {Array.from(
                              { length: h * GRID_COLUMNS },
                              (_, i) => (
                                <b
                                  key={i}
                                  className={i % GRID_COLUMNS < w ? "f" : ""}
                                />
                              )
                            )}
                          </i>
                          {sizeLabel(w, h)}
                        </button>
                      );
                    })}
                  </div>
                  {spec.sizes.length === 1 && (
                    <span className="pw-phint">{t("widget_one_size")}</span>
                  )}
                </div>
                <div className="pw-fl">
                  <span>{t("widget_position")}</span>
                  <div className="pw-pos">
                    <span className="pw-pos__v">
                      {t("widget_position_value", {
                        col: selectedWidget.col,
                        row: selectedWidget.row,
                      })}
                    </span>
                    <div className="pw-pad" role="group">
                      <span />
                      <PadButton
                        label={t("widget_move_up")}
                        path="m3.5 10 4.5-4.5 4.5 4.5"
                        onClick={() => nudge(selectedWidget.id, 0, -1)}
                      />
                      <span />
                      <PadButton
                        label={t("widget_move_left")}
                        path="m10 3.5-4.5 4.5 4.5 4.5"
                        onClick={() => nudge(selectedWidget.id, -1, 0)}
                      />
                      <PadButton
                        label={t("widget_move_down")}
                        path="m3.5 6 4.5 4.5 4.5-4.5"
                        onClick={() => nudge(selectedWidget.id, 0, 1)}
                      />
                      <PadButton
                        label={t("widget_move_right")}
                        path="m6 3.5 4.5 4.5-4.5 4.5"
                        onClick={() => nudge(selectedWidget.id, 1, 0)}
                      />
                    </div>
                  </div>
                  <button
                    type="button"
                    className="pw-btn pw-btn--sm pw-free"
                    onClick={() => moveToFree(selectedWidget.id)}
                  >
                    {t("widget_move_free")}
                  </button>
                </div>
              </div>
            </div>
            <div className="pw-pn__f">
              <button
                type="button"
                className="pw-btn pw-btn--sm pw-btn--danger"
                onClick={() => remove(selectedWidget.id)}
              >
                <TrashIcon size={16} />
                {t("widget_remove_button")}
              </button>
              <span className="pw-sp" />
              <button
                type="button"
                className="pw-btn pw-btn--sm"
                onClick={() => {
                  setSelected(null);
                  setPanel("lib");
                }}
              >
                {t("widgets_done")}
              </button>
            </div>
          </section>
        );
      })()
    : null;

  const sidePanel =
    editing && panel
      ? panel === "edit" && editPanel
        ? editPanel
        : libraryPanel
      : null;

  return (
    <div className={rootClass}>
      {sidePanel &&
        panelHost &&
        createPortal(
          <aside className={`pw-side${narrow ? " pw-side--sheet" : ""}`}>
            {sidePanel}
          </aside>,
          panelHost
        )}

      <div className="pw-grid" ref={gridRef}>
        {cells.map(({ col, row }) => {
          const isTarget =
            target?.col === col && target?.row === row && panel === "lib";
          return (
            <button
              key={`${col},${row}`}
              type="button"
              className={`pw-cell${isTarget ? " pw-cell--tgt" : ""}`}
              style={{ gridColumn: col, gridRow: row }}
              aria-label={t("widget_add_at_aria", { row, col })}
              title={t("widget_add_here_title")}
              onClick={() => {
                setPanel("lib");
                setTarget({ col, row });
                setSelected(null);
                setQuery("");
              }}
            >
              <PlusIcon size={16} />
              <span>{isTarget ? t("widget_adds_here") : t("widget_add")}</span>
            </button>
          );
        })}

        {footprint && (
          <div
            className={`pw-fp${footprintBad ? " pw-fp--bad" : ""}${
              dragged ? " pw-fp--move" : ""
            }`}
            style={gridArea(footprint)}
          >
            {footprintLabel}
          </div>
        )}

        {ordered.map((widget) => {
          const spec = widgetType(widget.type);
          if (!spec) return null;
          const isBad = editing && Boolean(bad[widget.id]);
          const isDragged = drag?.id === widget.id;
          const className = [
            "pw",
            editing ? "pw--edit" : "",
            editing && selected === widget.id ? "pw--sel" : "",
            isBad ? "pw--bad" : "",
            isDragged
              ? drag?.kind === "resize"
                ? "pw--sizing"
                : "pw--lift"
              : "",
            newId === widget.id ? "pw--new" : "",
          ]
            .filter(Boolean)
            .join(" ");
          const style: CSSProperties = narrow
            ? { gridRow: `span ${widget.h}` }
            : gridArea(widget);
          const Body = spec.Body;
          const canResize = editing && !narrow && spec.sizes.length > 1;
          const showSize = drag?.kind === "resize" && isDragged;
          const shownSize =
            showSize && ghost
              ? sizeLabel(ghost.w, ghost.h)
              : sizeLabel(widget.w, widget.h);
          return (
            <article
              key={widget.id}
              className={className}
              style={style}
              aria-label={name(widget.type)}
              data-wid={widget.id}
              onPointerDown={(e) => {
                if (!editing || narrow) return;
                const el = e.target as HTMLElement;
                if (el.closest("button, .pw-wr")) return;
                startDrag(e, "move", { id: widget.id });
              }}
              onClick={() => {
                if (!editing || noClickRef.current) return;
                openEdit(widget.id);
              }}
            >
              <Body widget={widget} editing={editing} />
              {editing && (
                <>
                  <div className="pw-wt">
                    <span
                      className="pw-wt__g"
                      title={t("widget_drag_to_move")}
                      aria-hidden="true"
                    >
                      <svg viewBox="0 0 16 16">
                        {[4, 8, 12].flatMap((cy) =>
                          [6, 10].map((cx) => (
                            <circle
                              key={`${cx}${cy}`}
                              cx={cx}
                              cy={cy}
                              r="1.2"
                            />
                          ))
                        )}
                      </svg>
                    </span>
                    <span className="pw-wt__n">{name(widget.type)}</span>
                    <button
                      type="button"
                      className="pw-wt__b"
                      onClick={(e) => {
                        e.stopPropagation();
                        openEdit(widget.id);
                      }}
                      aria-label={t("widget_edit", { name: name(widget.type) })}
                      title={t("widget_edit_title")}
                    >
                      <PencilIcon size={16} />
                    </button>
                    <button
                      type="button"
                      className="pw-wt__b pw-wt__b--x"
                      onClick={(e) => {
                        e.stopPropagation();
                        remove(widget.id);
                      }}
                      aria-label={t("widget_remove", {
                        name: name(widget.type),
                      })}
                      title={t("widget_remove_title")}
                    >
                      <XIcon size={16} />
                    </button>
                  </div>
                  {isBad && (
                    <span className="pw-wbad">{t("widget_overlaps")}</span>
                  )}
                  {showSize && <span className="pw-wsize">{shownSize}</span>}
                  {canResize && (
                    <span
                      className="pw-wr"
                      title={t("widget_drag_to_resize")}
                      aria-hidden="true"
                      onPointerDown={(e) =>
                        startDrag(e, "resize", { id: widget.id })
                      }
                    />
                  )}
                </>
              )}
            </article>
          );
        })}
      </div>

      <div className="pw-dock">
        {toast && (
          <div
            className={`pw-toast${narrow ? " pw-toast--narrow" : ""}`}
            role="status"
          >
            <span>{toast.text}</span>
            {toast.undo ? (
              <button
                type="button"
                onClick={() => {
                  say(null);
                  undo();
                }}
              >
                {t("widgets_undo")}
              </button>
            ) : (
              <span className="pw-toast__sp" />
            )}
          </div>
        )}
        {editing && (
          <div
            className={`pw-bar${narrow ? " pw-bar--narrow" : ""}`}
            role="toolbar"
            aria-label={t("customize_widgets")}
          >
            {!narrow && (
              <>
                <button
                  type="button"
                  className="pw-btn pw-btn--icon"
                  onClick={() => {
                    say(null);
                    undo();
                  }}
                  aria-disabled={!canUndo}
                  aria-label={t("widgets_undo")}
                  title={t("widgets_undo_title")}
                >
                  <svg
                    className="pw-ics"
                    viewBox="0 0 16 16"
                    aria-hidden="true"
                  >
                    <path d="M5.5 3 2.5 6l3 3" />
                    <path d="M2.5 6h7a3.5 3.5 0 0 1 0 7H8" />
                  </svg>
                </button>
                <button
                  type="button"
                  className="pw-btn pw-btn--icon"
                  onClick={() => {
                    say(null);
                    redo();
                  }}
                  aria-disabled={!canRedo}
                  aria-label={t("widgets_redo")}
                  title={t("widgets_redo_title")}
                >
                  <svg
                    className="pw-ics"
                    viewBox="0 0 16 16"
                    aria-hidden="true"
                  >
                    <path d="m10.5 3 3 3-3 3" />
                    <path d="M13.5 6h-7a3.5 3.5 0 0 0 0 7H8" />
                  </svg>
                </button>
                <span className="pw-sep" />
                <div className="pw-meter">
                  {t("widgets_rows", { count: Math.max(used, 1) })}
                </div>
                <span className="pw-sep" />
                {badCount > 0 ? (
                  <div className="pw-cf" role="status">
                    {t("widgets_overlap_count", { count: badCount })}
                    <button type="button" onClick={fixAll}>
                      {t("widgets_fix")}
                    </button>
                  </div>
                ) : (
                  <span className="pw-ok">
                    <CheckIcon size={16} />
                    {t("widgets_no_overlaps")}
                  </span>
                )}
                <span className="pw-sep" />
              </>
            )}
            <button
              type="button"
              className={`pw-btn${panel === "lib" ? " pw-btn--on" : ""}`}
              onClick={() => {
                setPanel((p) => (p === "lib" ? null : "lib"));
                setSelected(null);
              }}
              aria-expanded={panel === "lib"}
            >
              <PlusIcon size={16} />
              {t("widgets_add")}
            </button>
            {narrow && <span className="pw-sp" />}
            <button
              type="button"
              className="pw-btn pw-btn--primary"
              onClick={done}
            >
              {t("widgets_done")}
            </button>
          </div>
        )}
      </div>

      {chip &&
        createPortal(
          <div
            className="pw-dragchip"
            ref={chipRef}
            style={{
              transform: dragRef.current
                ? `translate(${dragRef.current.x + 14}px, ${dragRef.current.y + 12}px)`
                : undefined,
            }}
          >
            {widgetType(chip) && <MiniPreview type={widgetType(chip)!} />}
            {name(chip)}
          </div>,
          document.body
        )}
    </div>
  );
}

function PadButton({
  label,
  path,
  onClick,
}: Readonly<{ label: string; path: string; onClick: () => void }>) {
  return (
    <button
      type="button"
      className="pw-btn"
      onClick={onClick}
      aria-label={label}
      title={label}
    >
      <svg className="pw-ics" viewBox="0 0 16 16" aria-hidden="true">
        <path d={path} />
      </svg>
    </button>
  );
}

function slam(el: HTMLElement) {
  if (reducedMotion()) return;
  el.animate([{ transform: "scale(1.03)" }, { transform: "none" }], {
    duration: 130,
    easing: "cubic-bezier(.55,0,.85,.45)",
  });
}

function dust(grid: HTMLElement, el: HTMLElement) {
  const x0 = el.offsetLeft;
  const y0 = el.offsetTop;
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  const count = Math.min(26, 10 + Math.round(w / 40));
  for (let i = 0; i < count; i++) {
    const puff = document.createElement("i");
    puff.className = "pw-dust";
    const bottom = i < count - 6;
    const left = i % 2 === 1;
    const size = 10 + Math.random() * 14;
    let x: number;
    let y: number;
    let dx: number;
    let dy: number;
    if (bottom) {
      x = x0 + Math.random() * w;
      y = y0 + h + 1 + Math.random() * 3;
      dx = ((x - (x0 + w / 2)) / (w / 2)) * (14 + Math.random() * 26);
      dy = Math.random() * 8 - 3;
    } else {
      x = left ? x0 - 2 : x0 + w + 2;
      y = y0 + h - Math.random() * Math.min(48, h * 0.35);
      dx = (left ? -1 : 1) * (12 + Math.random() * 22);
      dy = -(Math.random() * 10);
    }
    puff.style.cssText = `left: ${x - size / 2}px; top: ${y - size / 2}px; width: ${size}px; height: ${size}px`;
    grid.appendChild(puff);
    const animation = puff.animate(
      [
        { transform: "translate(0, 0) scale(.5)", opacity: 0.9 },
        {
          transform: `translate(${dx}px, ${dy}px) scale(${1.4 + Math.random()})`,
          opacity: 0,
        },
      ],
      {
        duration: 480 + Math.random() * 360,
        easing: "cubic-bezier(.15,.7,.3,1)",
      }
    );
    animation.onfinish = () => puff.remove();
    window.setTimeout(() => puff.remove(), 1200);
  }
}

import { useCallback, useEffect, useRef, useState } from "react";
import { DEFAULT_LAYOUT, widgetType } from "./widget-catalog";
import type { PlacedWidget } from "./grid-model";

const HISTORY_LIMIT = 60;

type Layout = readonly PlacedWidget[];

interface LayoutState {
  widgets: Layout;
  past: Layout[];
  future: Layout[];
}

const storageKey = (userId: string) => `profile-widgets:${userId}`;

function isPlacedWidget(value: unknown): value is PlacedWidget {
  if (!value || typeof value !== "object") return false;
  const w = value as Record<string, unknown>;
  return (
    typeof w.id === "string" &&
    typeof w.type === "string" &&
    [w.col, w.row, w.w, w.h].every(
      (n) => typeof n === "number" && Number.isInteger(n) && n >= 1
    ) &&
    Boolean(widgetType(w.type))
  );
}

function readLayout(userId: string): Layout {
  try {
    const raw = localStorage.getItem(storageKey(userId));
    if (!raw) return DEFAULT_LAYOUT;
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return DEFAULT_LAYOUT;
    return parsed.filter(isPlacedWidget);
  } catch {
    return DEFAULT_LAYOUT;
  }
}

const fresh = (userId: string): LayoutState => ({
  widgets: readLayout(userId),
  past: [],
  future: [],
});

export function useWidgetLayout(userId: string) {
  const [state, setState] = useState(() => fresh(userId));

  const loaded = useRef<Layout | null>(state.widgets);

  useEffect(() => {
    if (state.widgets === loaded.current) return;
    loaded.current = null;
    localStorage.setItem(storageKey(userId), JSON.stringify(state.widgets));
  }, [userId, state.widgets]);

  const commit = useCallback((next: Layout) => {
    setState((s) =>
      next === s.widgets
        ? s
        : {
            widgets: next,
            past: [...s.past, s.widgets].slice(-HISTORY_LIMIT),
            future: [],
          }
    );
  }, []);

  const undo = useCallback(() => {
    setState((s) =>
      s.past.length === 0
        ? s
        : {
            widgets: s.past[s.past.length - 1],
            past: s.past.slice(0, -1),
            future: [...s.future, s.widgets],
          }
    );
  }, []);

  const redo = useCallback(() => {
    setState((s) =>
      s.future.length === 0
        ? s
        : {
            widgets: s.future[s.future.length - 1],
            past: [...s.past, s.widgets],
            future: s.future.slice(0, -1),
          }
    );
  }, []);

  return {
    widgets: state.widgets,
    commit,
    undo,
    redo,
    canUndo: state.past.length > 0,
    canRedo: state.future.length > 0,
  };
}

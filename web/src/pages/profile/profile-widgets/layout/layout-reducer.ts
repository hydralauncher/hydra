import type { LayoutWidget } from "./layout-document";

const HISTORY_LIMIT = 60;

export interface LayoutSnapshot {
  widgets: readonly LayoutWidget[];
  highlightColor: string;
}

export interface LayoutState extends LayoutSnapshot {
  past: (readonly LayoutWidget[])[];
  future: (readonly LayoutWidget[])[];
}

export type LayoutAction =
  | { type: "reset"; snapshot: LayoutSnapshot }
  | { type: "commit"; snapshot: LayoutSnapshot }
  | { type: "undo" }
  | { type: "redo" };

export const createLayoutState = (snapshot: LayoutSnapshot): LayoutState => ({
  ...snapshot,
  past: [],
  future: [],
});

export function layoutReducer(
  state: LayoutState,
  action: LayoutAction
): LayoutState {
  switch (action.type) {
    case "reset":
      return createLayoutState(action.snapshot);
    case "commit":
      if (action.snapshot.widgets === state.widgets) {
        if (action.snapshot.highlightColor === state.highlightColor) {
          return state;
        }
        return { ...state, highlightColor: action.snapshot.highlightColor };
      }
      return {
        ...action.snapshot,
        past: [...state.past, state.widgets].slice(-HISTORY_LIMIT),
        future: [],
      };
    case "undo": {
      const previous = state.past[state.past.length - 1];
      if (!previous) return state;
      return {
        ...state,
        widgets: previous,
        past: state.past.slice(0, -1),
        future: [...state.future, state.widgets],
      };
    }
    case "redo": {
      const next = state.future[state.future.length - 1];
      if (!next) return state;
      return {
        ...state,
        widgets: next,
        past: [...state.past, state.widgets],
        future: state.future.slice(0, -1),
      };
    }
  }
}

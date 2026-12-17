import type { LayoutWidget } from "./layout-document";

const HISTORY_LIMIT = 60;

export interface LayoutSnapshot {
  widgets: readonly LayoutWidget[];
  highlightColor: string;
}

export interface LayoutState extends LayoutSnapshot {
  past: LayoutSnapshot[];
  future: LayoutSnapshot[];
}

export type LayoutAction =
  | { type: "reset"; snapshot: LayoutSnapshot }
  | { type: "commit"; snapshot: LayoutSnapshot }
  | { type: "checkpoint" }
  | { type: "preview"; snapshot: LayoutSnapshot }
  | { type: "undo" }
  | { type: "redo" };

const snapshotOf = (state: LayoutState): LayoutSnapshot => ({
  widgets: state.widgets,
  highlightColor: state.highlightColor,
});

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
      if (
        action.snapshot.widgets === state.widgets &&
        action.snapshot.highlightColor === state.highlightColor
      ) {
        return state;
      }
      return {
        ...action.snapshot,
        past: [...state.past, snapshotOf(state)].slice(-HISTORY_LIMIT),
        future: [],
      };
    case "checkpoint":
      return {
        ...state,
        past: [...state.past, snapshotOf(state)].slice(-HISTORY_LIMIT),
        future: [],
      };
    case "preview":
      return { ...state, ...action.snapshot };
    case "undo": {
      const previous = state.past[state.past.length - 1];
      if (!previous) return state;
      return {
        ...previous,
        past: state.past.slice(0, -1),
        future: [...state.future, snapshotOf(state)],
      };
    }
    case "redo": {
      const next = state.future[state.future.length - 1];
      if (!next) return state;
      return {
        ...next,
        past: [...state.past, snapshotOf(state)],
        future: state.future.slice(0, -1),
      };
    }
  }
}

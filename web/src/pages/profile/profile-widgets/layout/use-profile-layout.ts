import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { logger } from "@renderer/logger";
import { defaultLayout, parseLayout } from "../registry/widget-registry";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  isHexColor,
  type LayoutDocument,
  type LayoutWidget,
} from "./layout-document";
import { layoutStore } from "./layout-store";
import {
  createLayoutState,
  layoutReducer,
  type LayoutSnapshot,
} from "./layout-reducer";

const initialSnapshot = (): LayoutSnapshot => ({
  widgets: defaultLayout().widgets,
  highlightColor: DEFAULT_HIGHLIGHT_COLOR,
});

export function useProfileLayout(userId: string, isEditing: boolean) {
  const [state, dispatch] = useReducer(layoutReducer, undefined, () =>
    createLayoutState(initialSnapshot())
  );
  const [isLoaded, setIsLoaded] = useState(false);
  const versionRef = useRef(0);
  const savedRef = useRef<LayoutSnapshot>(state);
  const stateRef = useRef(state);
  stateRef.current = state;

  useEffect(() => {
    let cancelled = false;
    setIsLoaded(false);
    layoutStore
      .load(userId)
      .then((stored) => {
        if (cancelled) return;
        const layout = stored ? parseLayout(stored.layout) : null;
        const snapshot: LayoutSnapshot = layout
          ? {
              widgets: layout.widgets,
              highlightColor: isHexColor(stored?.highlightColor)
                ? stored.highlightColor
                : DEFAULT_HIGHLIGHT_COLOR,
            }
          : initialSnapshot();
        versionRef.current = stored?.version ?? 0;
        savedRef.current = snapshot;
        dispatch({ type: "reset", snapshot });
        setIsLoaded(true);
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setIsLoaded(true);
      });
    return () => {
      cancelled = true;
    };
  }, [userId]);

  const wasEditing = useRef(isEditing);
  useEffect(() => {
    const finished = wasEditing.current && !isEditing;
    wasEditing.current = isEditing;
    if (!finished) return;
    const current = stateRef.current;
    const saved = savedRef.current;
    if (
      current.widgets === saved.widgets &&
      current.highlightColor === saved.highlightColor
    ) {
      return;
    }
    const layout: LayoutDocument = {
      schemaVersion: 1,
      columns: 4,
      widgets: [...current.widgets],
    };
    const snapshot: LayoutSnapshot = {
      widgets: current.widgets,
      highlightColor: current.highlightColor,
    };
    layoutStore
      .save(userId, {
        baseVersion: versionRef.current,
        highlightColor: current.highlightColor,
        layout,
      })
      .then((result) => {
        versionRef.current = result.version;
        savedRef.current = snapshot;
      })
      .catch((error) => logger.error(error));
  }, [isEditing, userId]);

  const commitWidgets = useCallback(
    (widgets: readonly LayoutWidget[]) =>
      dispatch({
        type: "commit",
        snapshot: {
          widgets,
          highlightColor: stateRef.current.highlightColor,
        },
      }),
    []
  );

  const commitHighlight = useCallback(
    (highlightColor: string) =>
      dispatch({
        type: "commit",
        snapshot: { widgets: stateRef.current.widgets, highlightColor },
      }),
    []
  );

  return {
    widgets: state.widgets,
    highlightColor: state.highlightColor,
    isLoaded,
    canUndo: state.past.length > 0,
    canRedo: state.future.length > 0,
    commitWidgets,
    commitHighlight,
    undo: useCallback(() => dispatch({ type: "undo" }), []),
    redo: useCallback(() => dispatch({ type: "redo" }), []),
  };
}

import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { logger } from "@renderer/logger";
import { useToast } from "@renderer/hooks/use-toast";
import { defaultLayout, parseLayout } from "../registry/widget-registry";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  isHexColor,
  repairLayout,
  type HighlightStyle,
  type LayoutDocument,
  type LayoutWidget,
} from "./layout-document";
import { layoutStore } from "./api-layout-store";
import {
  LayoutForbiddenError,
  LayoutInvalidError,
  VersionConflictError,
} from "./layout-store";
import {
  createLayoutState,
  layoutReducer,
  type LayoutSnapshot,
} from "./layout-reducer";

const initialSnapshot = (): LayoutSnapshot => ({
  widgets: defaultLayout().widgets,
  highlightColor: DEFAULT_HIGHLIGHT_COLOR,
  highlightStyle: "tones",
});

interface FallbackGame {
  shop: string;
  objectId: string;
}

interface ProfileLayoutOptions {
  onForbidden: () => void;
  fallbackGame: FallbackGame | null;
}

export function useProfileLayout(
  userId: string,
  isEditing: boolean,
  { onForbidden, fallbackGame }: Readonly<ProfileLayoutOptions>
) {
  const { t } = useTranslation("user_profile");
  const { showErrorToast, showConflictToast } = useToast();
  const [state, dispatch] = useReducer(layoutReducer, undefined, () =>
    createLayoutState(initialSnapshot())
  );
  const [isLoaded, setIsLoaded] = useState(false);
  const [hasLoadFailed, setHasLoadFailed] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const inFlightRef = useRef<Promise<boolean> | null>(null);
  const versionRef = useRef(0);
  const savedRef = useRef<LayoutSnapshot>(state);
  const stateRef = useRef(state);
  stateRef.current = state;
  const fallbackGameRef = useRef(fallbackGame);
  fallbackGameRef.current = fallbackGame;
  const isLoadedRef = useRef(false);
  isLoadedRef.current = isLoaded && !hasLoadFailed;

  useEffect(() => {
    let cancelled = false;
    setIsLoaded(false);
    setHasLoadFailed(false);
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
              highlightStyle: layout.highlightStyle ?? "tones",
            }
          : initialSnapshot();
        versionRef.current = stored?.version ?? 0;
        savedRef.current = snapshot;
        dispatch({ type: "reset", snapshot });
        setIsLoaded(true);
      })
      .catch((error) => {
        logger.error(error);
        if (cancelled) return;
        setHasLoadFailed(true);
        setIsLoaded(true);
      });
    return () => {
      cancelled = true;
    };
  }, [userId]);

  const reportFailure = useCallback(
    (error: unknown) => {
      if (error instanceof VersionConflictError) {
        showConflictToast(t("profile_layout_conflict"), t("reload"));
        return;
      }
      if (error instanceof LayoutForbiddenError) {
        showErrorToast(t("profile_layout_forbidden"));
        dispatch({ type: "reset", snapshot: savedRef.current });
        onForbidden();
        return;
      }
      if (error instanceof LayoutInvalidError) {
        if (import.meta.env.DEV) {
          logger.error("profile layout rejected", {
            path: error.path,
            reason: error.reason,
          });
        }
      } else {
        logger.error(error);
      }
      showErrorToast(t("profile_layout_save_failed"));
    },
    [onForbidden, showConflictToast, showErrorToast, t]
  );

  const save = useCallback(
    (override?: readonly LayoutWidget[]): Promise<boolean> => {
      if (!isLoadedRef.current) return Promise.resolve(false);
      if (inFlightRef.current) {
        return inFlightRef.current.then((saved) =>
          saved ? saveRef.current(override) : false
        );
      }
      const repaired = repairLayout(override ?? stateRef.current.widgets);
      if (!repaired) {
        showErrorToast(t("widgets_fix_no_room"));
        return Promise.resolve(false);
      }
      const current = {
        ...stateRef.current,
        widgets: repaired.widgets,
      };
      const saved = savedRef.current;
      if (
        current.widgets === saved.widgets &&
        current.highlightColor === saved.highlightColor &&
        current.highlightStyle === saved.highlightStyle
      ) {
        return Promise.resolve(true);
      }
      const fallback = fallbackGameRef.current;
      const layout: LayoutDocument = {
        schemaVersion: 1,
        columns: 4,
        widgets: current.widgets.map((widget) =>
          widget.type === "fav" && !widget.settings.shop && fallback
            ? { ...widget, settings: { ...widget.settings, ...fallback } }
            : widget
        ),
        highlightStyle: current.highlightStyle,
      };
      const snapshot: LayoutSnapshot = {
        widgets: current.widgets,
        highlightColor: current.highlightColor,
        highlightStyle: current.highlightStyle,
      };
      setIsSaving(true);
      const request = layoutStore
        .save(userId, {
          baseVersion: versionRef.current,
          highlightColor: current.highlightColor,
          layout,
        })
        .then((result) => {
          versionRef.current = result.version;
          savedRef.current = snapshot;
          return true;
        })
        .catch((error) => {
          reportFailure(error);
          return false;
        })
        .finally(() => {
          inFlightRef.current = null;
          setIsSaving(false);
        });
      inFlightRef.current = request;
      return request;
    },
    [reportFailure, showErrorToast, t, userId]
  );
  const saveRef = useRef(save);
  saveRef.current = save;

  const wasEditing = useRef(isEditing);
  useEffect(() => {
    const finished = wasEditing.current && !isEditing;
    wasEditing.current = isEditing;
    if (finished) void saveRef.current();
  }, [isEditing]);

  useEffect(
    () => () => {
      void saveRef.current();
    },
    [userId]
  );

  const commitWidgets = useCallback(
    (widgets: readonly LayoutWidget[]) =>
      dispatch({
        type: "commit",
        snapshot: { ...stateRef.current, widgets },
      }),
    []
  );

  const commitHighlight = useCallback(
    (highlightColor: string) =>
      dispatch({
        type: "commit",
        snapshot: { ...stateRef.current, highlightColor },
      }),
    []
  );

  const commitHighlightStyle = useCallback(
    (highlightStyle: HighlightStyle) =>
      dispatch({
        type: "commit",
        snapshot: { ...stateRef.current, highlightStyle },
      }),
    []
  );

  return {
    widgets: state.widgets,
    highlightColor: state.highlightColor,
    highlightStyle: state.highlightStyle,
    isLoaded,
    hasLoadFailed,
    isSaving,
    save,
    canUndo: state.past.length > 0,
    canRedo: state.future.length > 0,
    commitWidgets,
    commitHighlight,
    commitHighlightStyle,
    undo: useCallback(() => dispatch({ type: "undo" }), []),
    redo: useCallback(() => dispatch({ type: "redo" }), []),
  };
}

import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { logger } from "@renderer/logger";
import { useToast } from "@renderer/hooks/use-toast";
import { parseLayout } from "../registry/widget-registry";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  isHexColor,
  repairLayout,
  type LayoutDocument,
  type LayoutWidget,
} from "./layout-document";
import { fromWireLayout, layoutStore } from "./api-layout-store";
import { setLayoutRules } from "./layout-rules";
import { holdEditorOpen, useOutsideChange } from "./layout-turns";
import {
  isOverviewFresh,
  loadOverview,
  onOverviewPatched,
  peekOverview,
  type OverviewResponse,
} from "./overview-api";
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

const emptySnapshot = (): LayoutSnapshot => ({
  widgets: [],
  highlightColor: DEFAULT_HIGHLIGHT_COLOR,
});

interface LoadedOverview {
  overview: OverviewResponse;
  snapshot: LayoutSnapshot;
}

const loadedFrom = (overview: OverviewResponse): LoadedOverview | null => {
  setLayoutRules(overview.rules);
  const layout = parseLayout(fromWireLayout(overview.layout));
  if (!layout) return null;
  return {
    overview,
    snapshot: {
      widgets: layout.widgets,
      highlightColor: isHexColor(overview.highlightColor)
        ? overview.highlightColor
        : DEFAULT_HIGHLIGHT_COLOR,
    },
  };
};

interface ProfileLayoutOptions {
  owner: boolean;
  onForbidden: () => void;
  onProblem: (text: string, problem: "error" | "conflict") => void;
}

export const REASON_MESSAGES: Readonly<Record<string, string>> = {
  "stats-required": "profile_layout_stats_required",
  "slot-unlock-all": "profile_layout_slot_unlock_all",
};

export function useProfileLayout(
  userId: string,
  isEditing: boolean,
  { owner, onForbidden, onProblem }: Readonly<ProfileLayoutOptions>
) {
  const { t } = useTranslation("user_profile");
  const { showErrorToast, showConflictToast } = useToast();
  const [initial] = useState(() => {
    const peeked = peekOverview(userId);
    return peeked ? loadedFrom(peeked) : null;
  });
  const [state, dispatch] = useReducer(layoutReducer, undefined, () =>
    createLayoutState(initial?.snapshot ?? emptySnapshot())
  );
  const [loaded, setLoaded] = useState<LoadedOverview | null>(initial);
  const [isLoaded, setIsLoaded] = useState(initial !== null);
  const [hasLoadFailed, setHasLoadFailed] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const isOpenRef = useRef(true);
  const inFlightRef = useRef<Promise<boolean> | null>(null);
  const versionRef = useRef(initial?.overview.version ?? 0);
  const savedRef = useRef<LayoutSnapshot>(initial?.snapshot ?? state);
  const appliedRef = useRef<OverviewResponse | null>(initial?.overview ?? null);
  const stateRef = useRef(state);
  stateRef.current = state;
  const isLoadedRef = useRef(false);
  isLoadedRef.current = isLoaded && !hasLoadFailed;

  const apply = useCallback((overview: OverviewResponse) => {
    const next = loadedFrom(overview);
    if (!next) throw new Error("profile layout could not be parsed");
    appliedRef.current = overview;
    versionRef.current = overview.version;
    savedRef.current = next.snapshot;
    dispatch({ type: "reset", snapshot: next.snapshot });
    setLoaded(next);
    setIsLoaded(true);
  }, []);

  const isPristine = useCallback(
    () =>
      !inFlightRef.current &&
      stateRef.current.widgets === savedRef.current.widgets &&
      stateRef.current.highlightColor === savedRef.current.highlightColor,
    []
  );

  useEffect(
    () =>
      onOverviewPatched((patchedId) => {
        if (patchedId !== userId || !isPristine()) return;
        const overview = peekOverview(userId);
        if (!overview || overview === appliedRef.current) return;
        if (overview.version <= versionRef.current) return;
        try {
          apply(overview);
        } catch (error) {
          logger.error(error);
        }
      }),
    [userId, apply, isPristine]
  );

  useEffect(() => {
    let cancelled = false;
    setHasLoadFailed(false);

    const peeked = peekOverview(userId);
    if (peeked && peeked !== appliedRef.current) {
      try {
        apply(peeked);
      } catch (error) {
        logger.error(error);
      }
    } else if (!peeked) {
      appliedRef.current = null;
      setIsLoaded(false);
    }

    if (peeked && isOverviewFresh(userId)) {
      return () => {
        cancelled = true;
      };
    }

    loadOverview(userId)
      .then((overview) => {
        if (cancelled || overview === appliedRef.current) return;
        if (appliedRef.current && !isPristine()) return;
        apply(overview);
      })
      .catch((error) => {
        logger.error(error);
        if (cancelled || appliedRef.current) return;
        setHasLoadFailed(true);
        setIsLoaded(true);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, attempt, apply, isPristine]);

  const retry = useCallback(() => setAttempt((count) => count + 1), []);

  const showProblem = useCallback(
    (text: string, problem: "error" | "conflict" = "error") => {
      if (isOpenRef.current) onProblem(text, problem);
      else if (problem === "conflict") showConflictToast(text, t("reload"));
      else showErrorToast(text);
    },
    [onProblem, showConflictToast, showErrorToast, t]
  );

  const reportFailure = useCallback(
    (error: unknown) => {
      if (error instanceof VersionConflictError) {
        showProblem(t("profile_layout_conflict"), "conflict");
        return;
      }
      if (error instanceof LayoutForbiddenError) {
        showProblem(t("profile_layout_forbidden"));
        dispatch({ type: "reset", snapshot: savedRef.current });
        onForbidden();
        return;
      }
      if (error instanceof LayoutInvalidError) {
        const reasonKey = REASON_MESSAGES[error.reason];
        if (reasonKey) {
          showProblem(t(reasonKey));
          return;
        }
        if (import.meta.env.DEV) {
          logger.error("profile layout rejected", {
            path: error.path,
            reason: error.reason,
          });
        }
      } else {
        logger.error(error);
      }
      showProblem(t("profile_layout_save_failed"));
    },
    [onForbidden, showProblem, t]
  );

  const save = useCallback(
    (override?: readonly LayoutWidget[]): Promise<boolean> => {
      if (!owner || !isLoadedRef.current) return Promise.resolve(false);
      if (inFlightRef.current) {
        return inFlightRef.current.then((saved) =>
          saved ? saveRef.current(override) : false
        );
      }
      const repaired = repairLayout(override ?? stateRef.current.widgets);
      if (!repaired) {
        showProblem(t("widgets_fix_no_room"));
        return Promise.resolve(false);
      }
      const current = {
        ...stateRef.current,
        widgets: repaired.widgets,
      };
      const saved = savedRef.current;
      if (
        current.widgets === saved.widgets &&
        current.highlightColor === saved.highlightColor
      ) {
        return Promise.resolve(true);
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
    [owner, reportFailure, showProblem, t, userId]
  );
  const saveRef = useRef(save);
  saveRef.current = save;

  const isOutsideChange = useOutsideChange();
  useEffect(
    () => (owner && isEditing ? holdEditorOpen() : undefined),
    [owner, isEditing]
  );

  const wasEditing = useRef(isEditing);
  useEffect(() => {
    const finished = wasEditing.current && !isEditing;
    wasEditing.current = isEditing;
    if (finished) void saveRef.current();
  }, [isEditing]);

  useEffect(() => {
    if (!owner) return undefined;
    isOpenRef.current = true;
    const flush = saveRef.current;
    return () => {
      isOpenRef.current = false;
      void flush();
    };
  }, [userId, owner]);

  const discard = useCallback(
    () => dispatch({ type: "reset", snapshot: savedRef.current }),
    []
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

  return {
    widgets: state.widgets,
    highlightColor: state.highlightColor,
    isLoaded: isLoaded && !(isEditing && isOutsideChange),
    hasLoadFailed,
    overview: loaded?.overview ?? null,
    seedWidgets: loaded?.snapshot.widgets ?? null,
    isDefault: loaded?.overview.isDefault ?? false,
    isSaving,
    isDirty:
      state.widgets !== savedRef.current.widgets ||
      state.highlightColor !== savedRef.current.highlightColor,
    retry,
    save,
    discard,
    canUndo: state.past.length > 0,
    canRedo: state.future.length > 0,
    commitWidgets,
    commitHighlight,
    undo: useCallback(() => dispatch({ type: "undo" }), []),
    redo: useCallback(() => dispatch({ type: "redo" }), []),
  };
}

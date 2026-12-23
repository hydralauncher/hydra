import { useCallback, useEffect, useRef } from "react";
import type { LayoutWidget } from "../layout/layout-document";
import type { useSelection } from "./use-selection";

export const OPEN_AFTER_LANDING_MS = 320;
export const OPEN_AFTER_DROP_MS = 420;

const LIST_SEARCH = ".widgets-panel__search input";

interface OpenSettingsOptions {
  isReady: boolean;
  isBlocked: boolean;
  narrow: boolean;
  widgets: readonly LayoutWidget[];
  selection: ReturnType<typeof useSelection>;
}

export function useOpenSettings(options: Readonly<OpenSettingsOptions>) {
  const { isReady, narrow } = options;
  const latest = useRef(options);
  latest.current = options;
  const pending = useRef<string | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const cancel = useCallback(() => {
    pending.current = null;
    window.clearTimeout(timer.current);
  }, []);

  const expect = useCallback(
    (id: string) => {
      cancel();
      pending.current = id;
    },
    [cancel]
  );

  const openAfter = useCallback(
    (id: string, delay: number) => {
      if (pending.current !== id) return;
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => {
        cancel();
        const now = latest.current;
        const { ids, panel, select } = now.selection;
        const isWaiting = now.narrow
          ? panel === null && ids.length === 0
          : panel === "library" && ids.length === 1 && ids[0] === id;
        if (
          !now.isReady ||
          now.isBlocked ||
          !isWaiting ||
          !now.widgets.some((widget) => widget.id === id) ||
          document.activeElement?.matches(LIST_SEARCH)
        ) {
          return;
        }
        select(id);
      }, delay);
    },
    [cancel]
  );

  useEffect(() => cancel, [isReady, narrow, cancel]);

  return { expect, openAfter, cancel };
}

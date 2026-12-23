import { useCallback, useEffect, useRef, useState } from "react";
import {
  useGamificationMissions,
  useGamificationProgress,
} from "@renderer/hooks";
import { useNow } from "./use-mission-format";

import { bridge } from "@renderer/platform";

const PROGRESS_CHANGE_REFRESH_DELAY_MS = 1000;
const FOCUS_REFRESH_MIN_INTERVAL_MS = 30 * 1000;
// After a failed rollover fetch, wait this long before trying the same period again.
const ROLLOVER_RETRY_MS = 30_000;

export function useMissionsRefresh() {
  const {
    missions,
    trails,
    refreshMissions: loadMissions,
    refreshTrails: loadTrails,
  } = useGamificationMissions();
  const { refreshProgress } = useGamificationProgress();
  const now = useNow();
  const lastRolloverRef = useRef<string | null>(null);
  const rolloverRetryAtRef = useRef(0);
  const [hasMissionsFailed, setHasMissionsFailed] = useState(false);
  const [hasTrailsFailed, setHasTrailsFailed] = useState(false);

  const refreshMissions = useCallback(async () => {
    const isLoaded = await loadMissions();
    setHasMissionsFailed(!isLoaded);
    return isLoaded;
  }, [loadMissions]);

  const refreshTrails = useCallback(async () => {
    const isLoaded = await loadTrails();
    setHasTrailsFailed(!isLoaded);
    return isLoaded;
  }, [loadTrails]);

  useEffect(() => {
    void refreshMissions();
    void refreshTrails();
  }, [refreshMissions, refreshTrails]);

  useEffect(() => {
    let timeout: ReturnType<typeof setTimeout> | undefined;
    let includeProgress = false;
    const scheduleRefresh = (withProgress: boolean) => {
      clearTimeout(timeout);
      includeProgress ||= withProgress;
      timeout = setTimeout(() => {
        void refreshMissions();
        void refreshTrails();
        if (includeProgress) void refreshProgress();
        includeProgress = false;
      }, PROGRESS_CHANGE_REFRESH_DELAY_MS);
    };
    let lastFocusRefreshAt = Date.now();
    const onFocus = () => {
      if (Date.now() - lastFocusRefreshAt < FOCUS_REFRESH_MIN_INTERVAL_MS) {
        return;
      }
      lastFocusRefreshAt = Date.now();
      scheduleRefresh(true);
    };
    const onSync = () => scheduleRefresh(false);

    globalThis.window.addEventListener("focus", onFocus);
    const unsubscribeSession = bridge.onGameSessionSynced(onSync);
    const unsubscribePlaytime = bridge.onGamePlaytimeSynced(onSync);

    return () => {
      clearTimeout(timeout);
      globalThis.window.removeEventListener("focus", onFocus);
      unsubscribeSession();
      unsubscribePlaytime();
    };
  }, [refreshMissions, refreshTrails, refreshProgress]);

  // Fetch again once a period rolls over while the tab is open.
  useEffect(() => {
    if (!missions) return;
    const nextReset = Math.min(
      Date.parse(missions.daily.resetsAt),
      Date.parse(missions.weekly.resetsAt)
    );
    const rolloverKey = `${missions.daily.period}:${missions.weekly.period}`;
    if (
      now >= nextReset &&
      now >= rolloverRetryAtRef.current &&
      lastRolloverRef.current !== rolloverKey
    ) {
      lastRolloverRef.current = rolloverKey;
      void refreshMissions().then((isLoaded) => {
        if (isLoaded) return;
        lastRolloverRef.current = null;
        rolloverRetryAtRef.current = Date.now() + ROLLOVER_RETRY_MS;
      });
    }
  }, [now, missions, refreshMissions]);

  return {
    missions,
    trails,
    now,
    hasMissionsFailed,
    hasTrailsFailed,
    refreshMissions,
    refreshTrails,
  };
}

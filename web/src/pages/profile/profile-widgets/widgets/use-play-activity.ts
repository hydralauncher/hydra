import { useContext, useEffect, useMemo, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import type { WidgetSettings } from "../layout/layout-document";
import { activityWeeks } from "../layout/layout-rules";
import { useWidgetSeed } from "./overview-seed";
import {
  buildHeatmap,
  normalizePlayActivity,
  type HeatmapCell,
} from "../../../leaderboards/global-leaderboard";

export type PlayActivityState = HeatmapCell[] | "none" | null;

const toCells = (response: unknown): PlayActivityState => {
  const activity = normalizePlayActivity(response);
  return buildHeatmap(activity.days, Date.now(), activity.weeks);
};

export function usePlayActivity(
  widgetId?: string,
  settings?: WidgetSettings
): PlayActivityState {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const needsAuth = Boolean(userDetails?.id);
  const [cells, setCells] = useState<PlayActivityState>(null);
  const seed = useWidgetSeed(widgetId, settings, "activity");
  const seeded = useMemo<PlayActivityState>(() => {
    if (!seed) return null;
    try {
      return toCells(seed);
    } catch {
      return null;
    }
  }, [seed]);

  useEffect(() => {
    if (!userId || seeded) return undefined;
    let isActive = true;
    bridge.hydraApi
      .get<unknown>(`/users/${userId}/play-activity`, {
        params: { weeks: activityWeeks() },
        needsAuth,
      })
      .then((response) => {
        if (!isActive) return;
        setCells(toCells(response));
      })
      .catch(() => {
        if (isActive) setCells("none");
      });
    return () => {
      isActive = false;
    };
  }, [userId, needsAuth, seeded]);

  return seeded ?? cells;
}

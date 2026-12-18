import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import {
  PLAY_ACTIVITY_WEEKS,
  buildHeatmap,
  normalizePlayActivity,
  type HeatmapCell,
} from "../../../leaderboards/global-leaderboard";

export type PlayActivityState = HeatmapCell[] | "none" | null;

export function usePlayActivity(): PlayActivityState {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const needsAuth = Boolean(userDetails?.id);
  const [cells, setCells] = useState<PlayActivityState>(null);

  useEffect(() => {
    if (!userId) return undefined;
    let isActive = true;
    bridge.hydraApi
      .get<unknown>(`/users/${userId}/play-activity`, {
        params: { weeks: PLAY_ACTIVITY_WEEKS },
        needsAuth,
      })
      .then((response) => {
        if (!isActive) return;
        const activity = normalizePlayActivity(response);
        setCells(buildHeatmap(activity.days, Date.now(), activity.weeks));
      })
      .catch(() => {
        if (isActive) setCells("none");
      });
    return () => {
      isActive = false;
    };
  }, [userId, needsAuth]);

  return cells;
}

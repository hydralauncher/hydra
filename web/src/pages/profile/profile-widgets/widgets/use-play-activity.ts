import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { bridge } from "@renderer/platform";
import {
  PLAY_ACTIVITY_WEEKS,
  buildHeatmap,
  normalizePlayActivity,
  type HeatmapCell,
} from "../../../leaderboards/global-leaderboard";

export type PlayActivityState = HeatmapCell[] | "hidden" | "none" | null;

export function usePlayActivity(): PlayActivityState {
  const { isMe } = useContext(userProfileContext);
  const [cells, setCells] = useState<HeatmapCell[] | "none" | null>(null);

  useEffect(() => {
    if (!isMe) return undefined;
    let isActive = true;
    bridge.hydraApi
      .get<unknown>("/users/me/play-activity", {
        params: { weeks: PLAY_ACTIVITY_WEEKS },
        needsAuth: true,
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
  }, [isMe]);

  return isMe ? cells : "hidden";
}

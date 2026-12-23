import { useEffect } from "react";
import { useGamificationMissions } from "@renderer/hooks";
import type { MissionsResponse, Trail } from "@types";

const FRESH_MS = 60_000;
const IDLE_TIMEOUT_MS = 3000;

const seen: {
  missions: MissionsResponse | null;
  missionsAt: number;
  trails: Trail[] | null;
  trailsAt: number;
} = { missions: null, missionsAt: 0, trails: null, trailsAt: 0 };

export function useRewardDot(isEnabled: boolean, canLoad: boolean) {
  const { missions, trails, refreshMissions, refreshTrails } =
    useGamificationMissions();

  useEffect(() => {
    if (seen.missions === missions) return;
    seen.missions = missions;
    seen.missionsAt = missions ? Date.now() : 0;
  }, [missions]);

  useEffect(() => {
    if (seen.trails === trails) return;
    seen.trails = trails;
    seen.trailsAt = trails ? Date.now() : 0;
  }, [trails]);

  useEffect(() => {
    if (!isEnabled || !canLoad) return undefined;

    const refreshStale = () => {
      const freshSince = Date.now() - FRESH_MS;
      if (seen.missionsAt < freshSince) void refreshMissions();
      if (seen.trailsAt < freshSince) void refreshTrails();
    };

    if (!window.requestIdleCallback) {
      const timeout = window.setTimeout(refreshStale, IDLE_TIMEOUT_MS);
      return () => window.clearTimeout(timeout);
    }

    const idle = window.requestIdleCallback(refreshStale, {
      timeout: IDLE_TIMEOUT_MS,
    });
    return () => window.cancelIdleCallback(idle);
  }, [isEnabled, canLoad, refreshMissions, refreshTrails]);

  if (!isEnabled) return false;

  const hasMission = [missions?.daily, missions?.weekly].some((period) =>
    period?.missions.some((mission) => mission.isComplete && !mission.isClaimed)
  );
  const hasTrailLevel = trails?.some((trail) =>
    trail.levels.some((level) => level.isReached && !level.isClaimed)
  );

  return hasMission || Boolean(hasTrailLevel);
}

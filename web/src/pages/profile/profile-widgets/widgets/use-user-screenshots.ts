import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import { buildUserScreenshotsPath } from "@shared";
import type { ProfileScreenshot, ScreenshotsResponse } from "@types";

const MAX_PAGES = 6;

export interface UserScreenshots {
  items: ProfileScreenshot[];
  isLoading: boolean;
}

export function useUserScreenshots(
  requiredIds: readonly string[] = []
): UserScreenshots {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const viewerId = userDetails?.id;
  const requiredKey = requiredIds.join(",");
  const [state, setState] = useState<UserScreenshots>({
    items: [],
    isLoading: true,
  });

  useEffect(() => {
    if (!userId) return;
    let cancelled = false;
    const required = requiredKey ? requiredKey.split(",") : [];

    const load = async () => {
      const items: ProfileScreenshot[] = [];
      let cursor: string | null = null;
      for (let page = 0; page < MAX_PAGES; page++) {
        const response: ScreenshotsResponse | null =
          await bridge.hydraApi.get<ScreenshotsResponse>(
            buildUserScreenshotsPath({ userId, cursor }),
            { needsAuth: Boolean(viewerId) }
          );
        if (cancelled) return;
        items.push(...(response?.items ?? []).filter((i) => i.thumbnailUrl));
        cursor = response?.nextCursor ?? null;
        const found = required.every((id) => items.some((i) => i.id === id));
        if (!cursor || found) break;
      }
      setState({ items, isLoading: false });
    };

    setState({ items: [], isLoading: true });
    load().catch((error) => {
      logger.error(error);
      if (!cancelled) setState({ items: [], isLoading: false });
    });
    return () => {
      cancelled = true;
    };
  }, [userId, viewerId, requiredKey]);

  return state;
}

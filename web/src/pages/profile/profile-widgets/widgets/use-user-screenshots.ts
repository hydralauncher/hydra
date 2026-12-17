import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import { buildUserScreenshotsPath } from "@shared";
import type { ProfileScreenshot, ScreenshotsResponse } from "@types";

const LATEST_TAKE = 24;

export interface UserScreenshots {
  items: ProfileScreenshot[];
  isLoading: boolean;
}

export function useUserScreenshots(): UserScreenshots {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const viewerId = userDetails?.id;
  const [state, setState] = useState<UserScreenshots>({
    items: [],
    isLoading: true,
  });

  useEffect(() => {
    if (!userId) return;
    let cancelled = false;
    setState({ items: [], isLoading: true });
    bridge.hydraApi
      .get<ScreenshotsResponse>(
        buildUserScreenshotsPath({ userId, take: LATEST_TAKE }),
        { needsAuth: Boolean(viewerId) }
      )
      .then((response) => {
        if (cancelled) return;
        setState({
          items: (response?.items ?? []).filter((item) => item.thumbnailUrl),
          isLoading: false,
        });
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setState({ items: [], isLoading: false });
      });
    return () => {
      cancelled = true;
    };
  }, [userId, viewerId]);

  return state;
}

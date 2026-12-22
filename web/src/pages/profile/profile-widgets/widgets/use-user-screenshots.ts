import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import { buildUserScreenshotsPath } from "@shared";
import type { ProfileScreenshot, ScreenshotsResponse } from "@types";
import type { WidgetSettings } from "../layout/layout-document";
import { useWidgetSeed } from "./overview-seed";

const MAX_PAGES = 6;

export interface UserScreenshots {
  items: ProfileScreenshot[];
  isLoading: boolean;
}

export function useUserScreenshots(
  requiredIds: readonly string[] = [],
  loadAll = false,
  widgetId?: string,
  settings?: WidgetSettings
): UserScreenshots {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const viewerId = userDetails?.id;
  const requiredKey = requiredIds.join(",");
  const seed = useWidgetSeed(widgetId, settings, "shots");
  const seededItems = useMemo(
    () =>
      seed && Array.isArray(seed.items)
        ? (seed.items as ProfileScreenshot[]).filter((i) => i.thumbnailUrl)
        : null,
    [seed]
  );
  const [state, setState] = useState<UserScreenshots>({
    items: [],
    isLoading: true,
  });
  const loadedRef = useRef<{
    key: string;
    items: ProfileScreenshot[];
    isComplete: boolean;
  }>({ key: "", items: [], isComplete: false });

  useEffect(() => {
    if (!userId || seededItems) return;
    let cancelled = false;
    const required = requiredKey ? requiredKey.split(",") : [];
    const ownerKey = `${userId}:${viewerId ?? ""}`;
    const loaded = loadedRef.current;
    if (
      loaded.key === ownerKey &&
      (loaded.isComplete ||
        (!loadAll &&
          required.every((id) => loaded.items.some((item) => item.id === id))))
    ) {
      setState({ items: loaded.items, isLoading: false });
      return;
    }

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
        if (!cursor || (found && !loadAll)) break;
      }
      loadedRef.current = {
        key: ownerKey,
        items,
        isComplete: loadAll || !cursor,
      };
      setState({ items, isLoading: false });
    };

    if (loaded.key !== ownerKey) setState({ items: [], isLoading: true });
    load().catch((error) => {
      logger.error(error);
      if (!cancelled) setState({ items: [], isLoading: false });
    });
    return () => {
      cancelled = true;
    };
  }, [userId, viewerId, requiredKey, loadAll, seededItems]);

  return seededItems ? { items: seededItems, isLoading: false } : state;
}

import { useCallback, useEffect, useRef, useState } from "react";
import {
  useScreenshotCollection,
  type ScreenshotFeedPage,
} from "@renderer/components/screenshots";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import {
  buildUserScreenshotGamesPath,
  buildUserScreenshotsPath,
  mergeScreenshotPages,
  SCREENSHOTS_PAGE_SIZE,
} from "@shared";
import type {
  ProfileScreenshot,
  ScreenshotGameFilterItem,
  ScreenshotGamesResponse,
  ScreenshotSort,
  ScreenshotsResponse,
} from "@types";
import {
  getListedGameValue,
  getScreenshotGameValue,
  parseGameValue,
} from "./capture-model";
import { useCaptureStatus, type CaptureStatus } from "./use-capture-status";

const MAX_PAGE_SIZE = 100;
const MAX_KEPT_FEEDS = 12;

const keptFeeds = new Map<string, ScreenshotFeedPage>();
const keptGames = new Map<string, ScreenshotGameFilterItem[]>();

const keepFeed = (key: string, page: ScreenshotFeedPage) => {
  keptFeeds.delete(key);
  keptFeeds.set(key, page);
  const [oldestKey] = keptFeeds.keys();
  if (keptFeeds.size > MAX_KEPT_FEEDS) keptFeeds.delete(oldestKey);
};

interface CaptureScreenshotsOptions {
  userId: string;
  sort: ScreenshotSort;
  game: string;
  isEnabled: boolean;
}

function useScreenshotGames(
  userId: string,
  viewerId: string | null,
  isEnabled: boolean
) {
  const key = `${userId}:${viewerId}`;
  const [games, setGames] = useState(() => keptGames.get(key) ?? []);
  const [status, setStatus] = useState<CaptureStatus>(() =>
    keptGames.has(key) ? "ready" : "loading"
  );
  const requestIdRef = useRef(0);

  const load = useCallback(async () => {
    const requestId = ++requestIdRef.current;
    const kept = keptGames.get(key);
    setGames(kept ?? []);
    setStatus(kept ? "ready" : "loading");

    try {
      const response = await bridge.hydraApi.get<ScreenshotGamesResponse>(
        buildUserScreenshotGamesPath(userId),
        { needsAuth: Boolean(viewerId) }
      );
      if (requestId !== requestIdRef.current) return;
      setGames(response?.items ?? []);
      setStatus("ready");
    } catch (error) {
      if (requestId !== requestIdRef.current) return;
      logger.error("Failed to load screenshot games", error);
      if (!kept) setStatus("failed");
    }
  }, [key, userId, viewerId]);

  useEffect(() => {
    if (isEnabled) void load();
    return () => {
      requestIdRef.current += 1;
    };
  }, [isEnabled, load]);

  useEffect(() => {
    if (status === "ready") keptGames.set(key, games);
  }, [games, key, status]);

  const removeOne = useCallback((removed: ProfileScreenshot) => {
    const value = getScreenshotGameValue(removed);
    setGames((current) =>
      current.map((game) =>
        getListedGameValue(game) === value
          ? { ...game, count: Math.max(0, game.count - 1) }
          : game
      )
    );
  }, []);

  return { games, status, load, removeOne };
}

export function useCaptureScreenshots({
  userId,
  sort,
  game,
  isEnabled,
}: CaptureScreenshotsOptions) {
  const { userDetails } = useUserDetails();
  const viewerId = userDetails?.id ?? null;
  const feedKey = [userId, viewerId, sort, game].join(":");
  const [refreshKey, setRefreshKey] = useState(0);
  const [settledKey, setSettledKey] = useState<string | null>(null);
  const servedKeyRef = useRef<string | null>(null);
  const refreshingKeyRef = useRef<string | null>(null);
  const cursorsRef = useRef(new Map<string, string | null>());
  const {
    games,
    status: gamesStatus,
    load: loadGames,
    removeOne,
  } = useScreenshotGames(userId, viewerId, isEnabled);

  const requestPage = useCallback(
    async (cursor: string | null, take: number) => {
      const response = await bridge.hydraApi.get<ScreenshotsResponse>(
        buildUserScreenshotsPath({
          userId,
          cursor,
          take,
          sort,
          ...parseGameValue(game),
        }),
        { needsAuth: Boolean(viewerId) }
      );
      return response ?? null;
    },
    [game, sort, userId, viewerId]
  );

  const requestFirstPages = useCallback(
    async (count: number): Promise<ScreenshotFeedPage | null> => {
      const first = await requestPage(
        null,
        Math.min(MAX_PAGE_SIZE, Math.max(SCREENSHOTS_PAGE_SIZE, count))
      );
      if (!first) return null;
      let items = first.items;
      let nextCursor = first.nextCursor;
      while (nextCursor && items.length < count) {
        const page = await requestPage(nextCursor, MAX_PAGE_SIZE);
        if (!page) break;
        items = mergeScreenshotPages(items, page.items);
        nextCursor = page.nextCursor;
      }
      return { ...first, items, nextCursor };
    },
    [requestPage]
  );

  const fetchPage = useCallback(
    async (cursor: string | null) => {
      let page: ScreenshotFeedPage | null;
      const kept = keptFeeds.get(feedKey);

      if (cursor) {
        page = await requestPage(cursor, SCREENSHOTS_PAGE_SIZE);
      } else if (kept && refreshingKeyRef.current !== feedKey) {
        servedKeyRef.current = feedKey;
        page = kept;
      } else {
        refreshingKeyRef.current = null;
        page = await requestFirstPages(kept?.items.length ?? 0).catch(
          (error) => {
            if (!kept) throw error;
            logger.error("Failed to refresh screenshots", error);
            return kept;
          }
        );
      }

      const lastItem = page?.items.at(-1);
      if (page && lastItem) {
        cursorsRef.current.set(`${feedKey}:${lastItem.id}`, page.nextCursor);
      }
      return page;
    },
    [feedKey, requestFirstPages, requestPage]
  );

  const collection = useScreenshotCollection({
    feedKey: isEnabled ? feedKey : null,
    refreshKey,
    fetchPage,
    onItemRemoved: removeOne,
  });
  const { feed } = collection;
  const {
    items,
    total,
    hiddenReason,
    hasLoaded,
    hasFailed,
    hasMore,
    isLoading,
    reload,
  } = feed;

  useEffect(() => {
    if (!hasLoaded || servedKeyRef.current !== feedKey) return;
    servedKeyRef.current = null;
    refreshingKeyRef.current = feedKey;
    setRefreshKey((current) => current + 1);
  }, [feedKey, hasLoaded]);

  useEffect(() => setSettledKey(feedKey), [feedKey]);

  const keptKeyRef = useRef(feedKey);
  useEffect(() => {
    if (keptKeyRef.current !== feedKey) {
      keptKeyRef.current = feedKey;
      return;
    }
    if (!hasLoaded || hasFailed || total === null) return;
    const lastItem = items.at(-1);
    const nextCursor = hasMore
      ? cursorsRef.current.get(`${feedKey}:${lastItem?.id}`)
      : null;
    if (nextCursor === undefined) keptFeeds.delete(feedKey);
    else keepFeed(feedKey, { items, total, hiddenReason, nextCursor });
  }, [feedKey, hasFailed, hasLoaded, hasMore, hiddenReason, items, total]);

  const retry = useCallback(() => {
    void loadGames();
    void reload();
  }, [loadGames, reload]);

  let rawStatus: CaptureStatus = "ready";
  if (!isEnabled) rawStatus = "absent";
  else if (settledKey !== feedKey) rawStatus = "loading";
  else if (hasFailed) rawStatus = "failed";
  else if (!hasLoaded || (isLoading && total === null)) rawStatus = "loading";

  return {
    collection,
    games,
    gamesStatus: isEnabled ? gamesStatus : "ready",
    status: useCaptureStatus(rawStatus, feedKey),
    retry,
  };
}

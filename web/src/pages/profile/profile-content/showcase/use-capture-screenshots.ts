import {
  useCallback,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import {
  useScreenshotCollection,
  type ScreenshotFeedPage,
} from "@renderer/components/screenshots";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import {
  applyScreenshotPatch,
  buildUserScreenshotGamesPath,
  buildUserScreenshotsPath,
  createScreenshotWriteBus,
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
  ALL_GAMES,
  getListedGameValue,
  getScreenshotGameValue,
  parseGameValue,
} from "./capture-model";
import { useCaptureStatus, type CaptureStatus } from "./use-capture-status";

const MAX_PAGE_SIZE = 100;
const MAX_KEPT_FEEDS = 12;
const NO_GAMES: ScreenshotGameFilterItem[] = [];

interface KeptFeed {
  userId: string;
  game: string;
  page: ScreenshotFeedPage;
}

const keptFeeds = new Map<string, KeptFeed>();
const keptGames = new Map<string, ScreenshotGameFilterItem[]>();

let session = 0;
let keptViewerId: string | null = null;
const sessionListeners = new Set<() => void>();

const dropKept = () => {
  keptFeeds.clear();
  keptGames.clear();
};

const startSession = () => {
  session += 1;
  dropKept();
  for (const listener of sessionListeners) listener();
};

bridge.onSignIn(startSession);
bridge.onSignOut(startSession);

const subscribeToSession = (listener: () => void) => {
  sessionListeners.add(listener);
  return () => {
    sessionListeners.delete(listener);
  };
};
const getSession = () => session;

const keepFeed = (key: string, feed: KeptFeed) => {
  keptFeeds.delete(key);
  keptFeeds.set(key, feed);
  const [oldestKey] = keptFeeds.keys();
  if (keptFeeds.size > MAX_KEPT_FEEDS) keptFeeds.delete(oldestKey);
};

const removeFromKeptFeeds = (removed: ProfileScreenshot) => {
  const removedGame = getScreenshotGameValue(removed);
  for (const [key, feed] of keptFeeds) {
    const { userId, game, page } = feed;
    if (userId !== removed.owner.id) continue;
    if (game !== ALL_GAMES && game !== removedGame) continue;
    keptFeeds.set(key, {
      ...feed,
      page: {
        ...page,
        items: page.items.filter((item) => item.id !== removed.id),
        total: Math.max(0, (page.total ?? 0) - 1),
      },
    });
  }
};

const writeBus = createScreenshotWriteBus();

writeBus.subscribe(({ screenshotId, patch }) => {
  if (patch === null) return;
  for (const [key, feed] of keptFeeds) {
    keptFeeds.set(key, {
      ...feed,
      page: {
        ...feed.page,
        items: feed.page.items.map((item) =>
          item.id === screenshotId ? applyScreenshotPatch(item, patch) : item
        ),
      },
    });
  }
});

interface CaptureScreenshotsOptions {
  userId: string;
  sort: ScreenshotSort;
  game: string;
  isEnabled: boolean;
}

interface GamesState {
  key: string;
  items: ScreenshotGameFilterItem[];
  status: CaptureStatus;
}

const readKeptGames = (key: string): GamesState => {
  const kept = keptGames.get(key);
  return { key, items: kept ?? NO_GAMES, status: kept ? "ready" : "loading" };
};

function useScreenshotGames(
  userId: string,
  viewerId: string | null,
  viewerKey: string,
  isEnabled: boolean
) {
  const key = `${userId}:${viewerKey}`;
  const [state, setState] = useState(() => readKeptGames(key));
  const { items: games, status } =
    state.key === key ? state : readKeptGames(key);
  const requestIdRef = useRef(0);

  const load = useCallback(async () => {
    const requestId = ++requestIdRef.current;
    const requestSession = session;
    const isOutdated = () =>
      requestId !== requestIdRef.current || requestSession !== session;
    setState(readKeptGames(key));

    try {
      const response = await bridge.hydraApi.get<ScreenshotGamesResponse>(
        buildUserScreenshotGamesPath(userId),
        { needsAuth: Boolean(viewerId) }
      );
      if (isOutdated()) return;
      keptGames.set(key, response?.items ?? []);
      setState(readKeptGames(key));
    } catch (error) {
      if (isOutdated()) return;
      logger.error("Failed to load screenshot games", error);
      if (!keptGames.has(key)) {
        setState({ key, items: NO_GAMES, status: "failed" });
      }
    }
  }, [key, userId, viewerId]);

  useEffect(() => {
    if (isEnabled) void load();
    return () => {
      requestIdRef.current += 1;
    };
  }, [isEnabled, load]);

  const removeOne = useCallback(
    (removed: ProfileScreenshot) => {
      const kept = keptGames.get(key);
      if (!kept) return;
      const value = getScreenshotGameValue(removed);
      keptGames.set(
        key,
        kept.map((game) =>
          getListedGameValue(game) === value
            ? { ...game, count: Math.max(0, game.count - 1) }
            : game
        )
      );
      setState(readKeptGames(key));
    },
    [key]
  );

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
  const currentSession = useSyncExternalStore(subscribeToSession, getSession);
  const viewerKey = `${viewerId}:${currentSession}`;
  const feedKey = [userId, viewerKey, sort, game].join(":");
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
  } = useScreenshotGames(userId, viewerId, viewerKey, isEnabled);

  useEffect(() => {
    if (keptViewerId !== viewerId) dropKept();
    keptViewerId = viewerId;
  }, [viewerId]);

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
      const kept = keptFeeds.get(feedKey)?.page;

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

  const onItemRemoved = useCallback(
    (removed: ProfileScreenshot) => {
      removeFromKeptFeeds(removed);
      removeOne(removed);
    },
    [removeOne]
  );

  const collection = useScreenshotCollection({
    feedKey: isEnabled ? feedKey : null,
    refreshKey,
    fetchPage,
    onItemRemoved,
    writeBus,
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
    if (currentSession !== session) return;
    if (!hasLoaded || hasFailed || total === null) return;
    const lastItem = items.at(-1);
    const nextCursor = hasMore
      ? cursorsRef.current.get(`${feedKey}:${lastItem?.id}`)
      : null;
    if (nextCursor === undefined) keptFeeds.delete(feedKey);
    else {
      keepFeed(feedKey, {
        userId,
        game,
        page: { items, total, hiddenReason, nextCursor },
      });
    }
  }, [
    currentSession,
    feedKey,
    game,
    hasFailed,
    hasLoaded,
    hasMore,
    hiddenReason,
    items,
    total,
    userId,
  ]);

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

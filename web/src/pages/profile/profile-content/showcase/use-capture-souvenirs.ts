import {
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { userProfileContext } from "@renderer/context";
import { SOUVENIRS_PAGE_SIZE } from "@shared";
import type { SouvenirSort } from "@types";
import { useCaptureStatus, type CaptureStatus } from "./use-capture-status";

const LARGE_PAGE_SIZE = 100;
const MAX_STALLED_PAGES = 3;

const loadedCounts = new Map<string, number>();

const toPageSize = (count: number) =>
  Math.min(LARGE_PAGE_SIZE, Math.max(SOUVENIRS_PAGE_SIZE, count));

export function useCaptureSouvenirs(
  userId: string,
  sortBy: SouvenirSort,
  shouldLoadAll: boolean
) {
  const {
    souvenirs,
    souvenirsTotal,
    souvenirsHiddenReason,
    hasMoreSouvenirs,
    isLoadingSouvenirs,
    hasSouvenirsFailed,
    hasMoreSouvenirsFailed,
    loadedSouvenirsSortBy,
    getUserSouvenirs,
    loadMoreSouvenirs,
  } = useContext(userProfileContext);
  const isReady = loadedSouvenirsSortBy === sortBy;
  const count = isReady ? souvenirs.length : 0;
  const stalledRef = useRef({ count: -1, pages: 0 });
  const [exhaustedCount, setExhaustedCount] = useState<number | null>(null);
  const latestRef = useRef({ getUserSouvenirs, isReady, count });
  latestRef.current = { getUserSouvenirs, isReady, count };
  const hasRequestedRef = useRef(false);

  const reload = useCallback(
    (loadedCount = latestRef.current.count) => {
      stalledRef.current = { count: -1, pages: 0 };
      setExhaustedCount(null);
      return latestRef.current.getUserSouvenirs(sortBy, {
        take: toPageSize(loadedCount),
        keepOnFailure: true,
      });
    },
    [sortBy]
  );

  useEffect(() => {
    const isFirstRequest = !hasRequestedRef.current;
    hasRequestedRef.current = true;
    const latest = latestRef.current;
    if (isFirstRequest && latest.isReady && latest.count > LARGE_PAGE_SIZE) {
      return;
    }
    if (isFirstRequest && !latest.isReady) {
      void reload(loadedCounts.get(userId) ?? 0);
      return;
    }
    void reload();
  }, [reload, userId]);

  useEffect(
    () => () => {
      hasRequestedRef.current = false;
    },
    []
  );

  useEffect(() => {
    if (isReady) loadedCounts.set(userId, count);
  }, [count, isReady, userId]);

  const previousRef = useRef({ count, isLoading: isLoadingSouvenirs });
  useEffect(() => {
    const previous = previousRef.current;
    previousRef.current = { count, isLoading: isLoadingSouvenirs };
    if (
      isReady &&
      previous.isLoading &&
      isLoadingSouvenirs &&
      count < previous.count
    ) {
      void reload();
    }
  }, [count, isLoadingSouvenirs, isReady, reload]);

  const hasMore = isReady && hasMoreSouvenirs && exhaustedCount !== count;

  const isRequestedRef = useRef(false);
  useLayoutEffect(() => {
    if (!isLoadingSouvenirs) isRequestedRef.current = false;
  });

  const requestMore = useCallback(
    (take = SOUVENIRS_PAGE_SIZE) => {
      if (isLoadingSouvenirs || isRequestedRef.current) return;
      const stalled = stalledRef.current;
      stalled.pages = stalled.count === count ? stalled.pages + 1 : 0;
      stalled.count = count;
      if (stalled.pages >= MAX_STALLED_PAGES) {
        setExhaustedCount(count);
        return;
      }
      isRequestedRef.current = true;
      void loadMoreSouvenirs(
        sortBy,
        stalled.pages > 0 ? LARGE_PAGE_SIZE : take
      );
    },
    [count, isLoadingSouvenirs, loadMoreSouvenirs, sortBy]
  );

  const loadMore = useCallback(
    (take?: number) => {
      if (hasMore) requestMore(take);
    },
    [hasMore, requestMore]
  );

  const loadLargePage = useCallback(
    () => loadMore(LARGE_PAGE_SIZE),
    [loadMore]
  );

  const hasMoreFailed = isReady && hasMoreSouvenirsFailed;

  useEffect(() => {
    if (shouldLoadAll && hasMore && !hasMoreFailed) loadLargePage();
  }, [hasMore, hasMoreFailed, loadLargePage, shouldLoadAll]);

  const retryMore = useCallback(() => {
    if (!isReady || !hasMoreSouvenirs) return;
    stalledRef.current = { count: -1, pages: 0 };
    setExhaustedCount(null);
    requestMore();
  }, [hasMoreSouvenirs, isReady, requestMore]);

  let rawStatus: CaptureStatus = "loading";
  if (isReady) rawStatus = "ready";
  else if (hasSouvenirsFailed && !isLoadingSouvenirs) rawStatus = "failed";

  return {
    items: souvenirs,
    total: souvenirsTotal,
    hiddenReason: isReady ? souvenirsHiddenReason : null,
    status: useCaptureStatus(rawStatus, sortBy),
    isLoading: isLoadingSouvenirs || rawStatus === "loading",
    hasMore,
    hasMoreFailed,
    isComplete: isReady && !hasMore,
    loadMore,
    loadLargePage,
    retryMore,
    reload,
  };
}

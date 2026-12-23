import { useCallback, useEffect, useMemo, useState } from "react";
import {
  useAppSelector,
  useGameCollections,
  useUserDetails,
} from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { GameCollection } from "@types";

export function useLibraryCollections(userId: string, isMe: boolean) {
  const { collections: own, hasLoaded, loadCollections } = useGameCollections();
  const hasOwnFailed = useAppSelector(
    (state) => state.collections.hasFailed && !state.collections.isLoading
  );
  const { userDetails } = useUserDetails();
  const viewerId = userDetails?.id;
  const [visited, setVisited] = useState<GameCollection[] | null>(null);
  const [hasVisitedFailed, setHasVisitedFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const retry = useCallback(() => setAttempt((current) => current + 1), []);

  useEffect(() => {
    if (isMe) {
      void loadCollections();
      return undefined;
    }

    let isCancelled = false;
    setHasVisitedFailed(false);
    bridge.hydraApi
      .get<GameCollection[]>(`/users/${userId}/collections`, {
        needsAuth: false,
      })
      .then((result) => {
        if (!isCancelled) setVisited(result ?? []);
      })
      .catch((error) => {
        logger.error("Failed to load the profile collections", error);
        if (!isCancelled) setHasVisitedFailed(true);
      });
    return () => {
      isCancelled = true;
    };
  }, [attempt, isMe, loadCollections, userId, viewerId]);

  const collections = useMemo(
    () =>
      isMe
        ? own
        : [...(visited ?? [])].sort((a, b) => a.name.localeCompare(b.name)),
    [isMe, own, visited]
  );

  const isLoaded = isMe ? hasLoaded : visited !== null;
  const hasFailed = !isLoaded && (isMe ? hasOwnFailed : hasVisitedFailed);

  return {
    collections,
    hasLoaded: isLoaded,
    hasFailed,
    isRetrying: attempt > 0 && !isLoaded && !hasFailed,
    retry,
  };
}

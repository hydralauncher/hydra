import { useCallback, useContext, useEffect, useMemo, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useAppSelector, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { GameCollection } from "@types";
import type { WidgetSettings } from "../layout/layout-document";
import { gameCover } from "./game-art";
import { useWidgetSeed } from "./overview-seed";
import { useProfileGeneration } from "./use-profile-generation";
import { useWidgetLibrary, type WidgetLibraryGame } from "./use-widget-library";

export interface ProfileCollection extends GameCollection {
  covers: string[];
}

interface LoadedCollections {
  subject: string;
  key: string;
  items: GameCollection[] | null;
}

interface ProfileCollections {
  status: "loading" | "failed" | "ready";
  collections: ProfileCollection[];
  isStale: boolean;
  retry: () => void;
}

const coversOf = (games: WidgetLibraryGame[], id: string) =>
  games
    .filter((game) => game.collectionIds?.includes(id))
    .sort(
      (a, b) =>
        (a.collectionPositions?.[id] ?? Number.MAX_SAFE_INTEGER) -
        (b.collectionPositions?.[id] ?? Number.MAX_SAFE_INTEGER)
    )
    .map(gameCover)
    .filter((cover): cover is string => Boolean(cover));

export function useProfileCollections(
  widgetId?: string,
  settings?: WidgetSettings
): ProfileCollections {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const needsAuth = Boolean(userDetails?.id);
  const seed = useWidgetSeed(widgetId, settings, "coll");
  const library = useWidgetLibrary(seed === null);
  const ownCount = useAppSelector((state) => state.collections.items.length);
  const generation = useProfileGeneration();
  const [attempt, setAttempt] = useState(0);
  const [latest, setLatest] = useState<LoadedCollections | null>(null);
  const subject = `${userId}:${userDetails?.id ?? "guest"}`;
  const loaded = latest?.subject === subject ? latest : null;
  const key = [subject, ownCount, generation, attempt].join(":");
  const retry = useCallback(() => setAttempt((count) => count + 1), []);

  useEffect(() => {
    if (!userId || seed) return undefined;
    let cancelled = false;
    bridge.hydraApi
      .get<GameCollection[]>(`/users/${userId}/collections`, { needsAuth })
      .then((result) => {
        if (!cancelled) setLatest({ subject, key, items: result ?? [] });
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setLatest({ subject, key, items: null });
      });
    return () => {
      cancelled = true;
    };
  }, [userId, needsAuth, subject, key, seed]);

  return useMemo(() => {
    if (seed) {
      const collection = seed.collection as
        ProfileCollection | null | undefined;
      return {
        status: "ready",
        collections: collection
          ? [{ ...collection, covers: collection.covers ?? [] }]
          : [],
        isStale: false,
        retry,
      };
    }
    const isStale = loaded?.key !== key;
    if (loaded && !loaded.items && !isStale) {
      return { status: "failed", collections: [], isStale, retry };
    }
    if (!loaded?.items || !library) {
      return { status: "loading", collections: [], isStale, retry };
    }
    return {
      status: "ready",
      collections: loaded.items.map((collection) => ({
        ...collection,
        covers: coversOf(library, collection.id),
      })),
      isStale,
      retry,
    };
  }, [loaded, library, seed, key, retry]);
}

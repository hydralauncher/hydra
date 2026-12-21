import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { UserGame } from "@types";
import { useProfileGeneration } from "./use-profile-generation";

const PAGE_SIZE = 100;
const MAX_PAGES = 20;
const CACHE_TTL_MS = 60_000;

export type WidgetLibraryGame = UserGame & {
  collectionIds?: string[];
  collectionPositions?: Record<string, number>;
};

interface LibraryPage {
  library: WidgetLibraryGame[];
}

const cache = new Map<
  string,
  { at: number; games: Promise<WidgetLibraryGame[]> }
>();

async function fetchLibrary(userId: string) {
  const games: WidgetLibraryGame[] = [];
  for (let page = 0; page < MAX_PAGES; page++) {
    const response = await bridge.hydraApi.get<LibraryPage>(
      `/users/${userId}/library?take=${PAGE_SIZE}&skip=${page * PAGE_SIZE}`,
      { needsAuth: false }
    );
    const batch = response?.library ?? [];
    games.push(...batch);
    if (batch.length < PAGE_SIZE) break;
  }
  return games;
}

function loadLibrary(userId: string, generation: number) {
  const key = `${userId}:${generation}`;
  const hit = cache.get(key);
  if (hit && Date.now() - hit.at < CACHE_TTL_MS) return hit.games;
  const games = fetchLibrary(userId);
  cache.set(key, { at: Date.now(), games });
  games.catch(() => cache.delete(key));
  return games;
}

export function useWidgetLibrary(enabled = true): WidgetLibraryGame[] | null {
  const { userProfile } = useContext(userProfileContext);
  const userId = userProfile?.id;
  const generation = useProfileGeneration();
  const [games, setGames] = useState<WidgetLibraryGame[] | null>(null);

  useEffect(() => {
    if (!userId || !enabled) return undefined;
    let cancelled = false;
    loadLibrary(userId, generation)
      .then((result) => {
        if (!cancelled) setGames(result);
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setGames([]);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, generation, enabled]);

  return games;
}

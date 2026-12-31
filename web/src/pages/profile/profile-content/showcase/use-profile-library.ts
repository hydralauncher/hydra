import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";
import { useAppSelector } from "@renderer/hooks";
import {
  appendProfileLibraryFilterParams,
  getProfileLibraryFilter,
  withCustomGames,
} from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import { PROFILE_CHANGED_EVENT } from "../../profile-widgets/widgets/use-profile-generation";
import {
  getLibraryKey,
  type LibrarySort,
  type ProfileLibraryGame,
} from "./library-model";

const PAGE_SIZE = 100;
const FRESH_MS = 60_000;
const REQUEST_TIMEOUT_MS = 15_000;
const MAX_PROFILES_IN_MEMORY = 5;

const REFRESH_EVENTS = [
  "hydra:game-pin-toggled",
  "hydra:game-favorite-toggled",
  "hydra:game-visibility-updated",
  "hydra:game-removed-from-library",
  PROFILE_CHANGED_EVENT,
];

const SERVER_SORT: Record<LibrarySort, Record<string, string>> = {
  playedRecently: { sortBy: "playedRecently" },
  playtime: { sortBy: "playtime" },
  achievementCount: { sortBy: "achievementCount" },
  titleAsc: { sortBy: "alphabetical", sortOrder: "asc" },
  titleDesc: { sortBy: "alphabetical", sortOrder: "desc" },
};

interface LibraryPage {
  library: ProfileLibraryGame[];
  pinnedGames: ProfileLibraryGame[];
}

interface LibrarySnapshot {
  games: ProfileLibraryGame[];
  hasLoaded: boolean;
  isComplete: boolean;
  hasFailed: boolean;
}

interface LibraryEntry {
  userId: string;
  snapshot: LibrarySnapshot;
  sort: LibrarySort | null;
  nextSkip: number;
  startedAt: number;
  requestId: number;
  isLoading: boolean;
  listeners: Set<() => void>;
}

const EMPTY_SNAPSHOT: LibrarySnapshot = {
  games: [],
  hasLoaded: false,
  isComplete: false,
  hasFailed: false,
};

const entries = new Map<string, LibraryEntry>();

const forgetOldEntries = () => {
  for (const [key, entry] of entries) {
    if (entries.size <= MAX_PROFILES_IN_MEMORY) return;
    if (entry.listeners.size === 0) entries.delete(key);
  }
};

const getEntry = (userId: string, viewerId: string | undefined) => {
  const key = `${userId}:${viewerId ?? ""}`;
  const known = entries.get(key);
  if (known) return known;

  const entry: LibraryEntry = {
    userId,
    snapshot: EMPTY_SNAPSHOT,
    sort: null,
    nextSkip: 0,
    startedAt: 0,
    requestId: 0,
    isLoading: false,
    listeners: new Set(),
  };
  entries.set(key, entry);
  forgetOldEntries();
  return entry;
};

const publish = (entry: LibraryEntry, update: Partial<LibrarySnapshot>) => {
  entry.snapshot = { ...entry.snapshot, ...update };
  entry.listeners.forEach((listener) => listener());
};

const requestPage = (userId: string, sort: LibrarySort, skip: number) => {
  const params = new URLSearchParams({
    take: String(PAGE_SIZE),
    skip: String(skip),
    ...SERVER_SORT[sort],
  });
  appendProfileLibraryFilterParams(
    params,
    withCustomGames(getProfileLibraryFilter("all"))
  );
  const url = `/users/${userId}/library?${params.toString()}`;
  const request = () =>
    bridge.hydraApi.get<LibraryPage>(url, {
      needsAuth: false,
      timeout: REQUEST_TIMEOUT_MS,
    });
  return request().catch(request);
};

const mergeGames = (
  games: ProfileLibraryGame[],
  additions: ProfileLibraryGame[]
) => {
  const known = new Set(games.map(getLibraryKey));
  return [
    ...games,
    ...additions.filter((game) => {
      const key = getLibraryKey(game);
      if (known.has(key)) return false;
      known.add(key);
      return true;
    }),
  ];
};

async function loadLibrary(
  entry: LibraryEntry,
  sort: LibrarySort,
  mode: "start" | "resume"
) {
  const requestId = ++entry.requestId;
  const isCurrent = () => entry.requestId === requestId;
  const isRefresh = entry.snapshot.isComplete;
  let games = mode === "resume" ? entry.snapshot.games : [];
  let skip = mode === "resume" ? entry.nextSkip : 0;

  entry.sort = sort;
  entry.isLoading = true;
  if (mode === "start") entry.startedAt = Date.now();
  if (entry.snapshot.hasFailed) publish(entry, { hasFailed: false });

  try {
    let isComplete = false;
    while (!isComplete) {
      const page = await requestPage(entry.userId, sort, skip);
      if (!isCurrent()) return;

      const library = page?.library ?? [];
      games = mergeGames(games, [...(page?.pinnedGames ?? []), ...library]);
      skip += PAGE_SIZE;
      isComplete = library.length < PAGE_SIZE;

      if (!isRefresh || isComplete) {
        entry.nextSkip = skip;
        publish(entry, { games, isComplete, hasLoaded: true });
      }
      if (!isComplete && entry.listeners.size === 0) {
        if (isRefresh) entry.startedAt = 0;
        break;
      }
    }
  } catch (error) {
    if (!isCurrent()) return;
    logger.error("Failed to load the profile library", error);
    if (isRefresh) entry.startedAt = 0;
    else publish(entry, { hasFailed: true });
  } finally {
    if (isCurrent()) entry.isLoading = false;
  }
}

const ensureLibrary = (entry: LibraryEntry, sort: LibrarySort) => {
  const { hasLoaded, isComplete } = entry.snapshot;
  const isFresh = Date.now() - entry.startedAt < FRESH_MS;
  const hasOtherOrder = !isComplete && entry.sort !== sort;

  if (entry.isLoading && !hasOtherOrder) return;
  if (isComplete && isFresh) return;
  const canResume = hasLoaded && !isComplete && isFresh && !hasOtherOrder;
  void loadLibrary(entry, sort, canResume ? "resume" : "start");
};

export function useProfileLibrary(userId: string, sort: LibrarySort) {
  const viewerId = useAppSelector((state) => state.userDetails.userDetails?.id);
  const entry = useMemo(() => getEntry(userId, viewerId), [userId, viewerId]);

  const subscribe = useCallback(
    (listener: () => void) => {
      entry.listeners.add(listener);
      return () => {
        entry.listeners.delete(listener);
      };
    },
    [entry]
  );
  const snapshot = useSyncExternalStore(subscribe, () => entry.snapshot);

  useEffect(() => ensureLibrary(entry, sort), [entry, sort]);

  useEffect(() => {
    const refresh = (event: Event) => {
      if (event.type === "hydra:game-removed-from-library") {
        const removed = (event as CustomEvent<ProfileLibraryGame>).detail;
        if (viewerId === entry.userId && removed) {
          publish(entry, {
            games: entry.snapshot.games.filter(
              (game) => getLibraryKey(game) !== getLibraryKey(removed)
            ),
          });
        }
      }
      void loadLibrary(entry, sort, "start");
    };
    REFRESH_EVENTS.forEach((name) => window.addEventListener(name, refresh));
    return () =>
      REFRESH_EVENTS.forEach((name) =>
        window.removeEventListener(name, refresh)
      );
  }, [entry, sort, viewerId]);

  const retry = useCallback(() => ensureLibrary(entry, sort), [entry, sort]);

  return { ...snapshot, retry };
}

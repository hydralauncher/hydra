import { isGameCompleted, readStoredProfileSort } from "@renderer/helpers";
import {
  getLibraryGameSource,
  isClassicsGame,
} from "@renderer/pages/library/library-category";
import { PROFILE_LIBRARY_SORT_STORAGE_KEY } from "@renderer/session-state-keys";
import { removeDiacritics } from "@shared";
import type { LibraryGamePresentation, UserGame } from "@types";
import type { LibraryFilters, LibraryShow, LibraryStore } from "./tab-state";

export type ProfileLibraryGame = UserGame & {
  collectionIds?: string[];
  platform?: string | null;
};

export type LibrarySort =
  "playedRecently" | "playtime" | "achievementCount" | "titleAsc" | "titleDesc";

export interface LibraryCounts {
  all: number;
  favorites: number;
  hidden: number;
  collections: ReadonlyMap<string, number>;
  stores: ReadonlyMap<LibraryStore, number>;
}

export const LIBRARY_STORES: readonly LibraryStore[] = [
  "hydra",
  "steam",
  "epic",
  "classics",
];

const LIBRARY_SORTS: readonly LibrarySort[] = [
  "playedRecently",
  "playtime",
  "achievementCount",
  "titleAsc",
  "titleDesc",
];

const COLLECTION_PREFIX = "collection:";
const MAX_INCOMPLETE_PERCENT = 99;

const titles = new Intl.Collator(undefined, {
  sensitivity: "base",
  numeric: true,
});

export const getLibraryKey = (
  game: Pick<UserGame, "shop" | "objectId">
): string => `${game.shop}:${game.objectId}`;

export const toCollectionShow = (collectionId: string): LibraryShow =>
  `${COLLECTION_PREFIX}${collectionId}`;

export const getShownCollectionId = (show: LibraryShow) =>
  show.startsWith(COLLECTION_PREFIX)
    ? show.slice(COLLECTION_PREFIX.length)
    : null;

export const readLibrarySort = (): LibrarySort => {
  const saved = localStorage.getItem(PROFILE_LIBRARY_SORT_STORAGE_KEY);
  return (
    LIBRARY_SORTS.find((sort) => sort === saved) ?? readStoredProfileSort()
  );
};

export const getLibraryStore = (game: ProfileLibraryGame): LibraryStore =>
  isClassicsGame(game) ? "classics" : getLibraryGameSource(game);

export const isLibraryGameCompleted = (game: UserGame) =>
  isGameCompleted(game.achievementCount, game.unlockedAchievementCount);

const getCompletion = (game: UserGame) =>
  game.achievementCount > 0
    ? Math.min(1, game.unlockedAchievementCount / game.achievementCount)
    : -1;

export const getCompletionPercent = (game: UserGame) =>
  Math.min(MAX_INCOMPLETE_PERCENT, Math.round(getCompletion(game) * 100));

const getTime = (date: Date | string | null | undefined) =>
  date ? new Date(date).getTime() : 0;

export const applyOwnLibrary = (
  games: ProfileLibraryGame[],
  owned: ReadonlyMap<string, LibraryGamePresentation>
): ProfileLibraryGame[] =>
  games.map((game) => {
    const own = owned.get(getLibraryKey(game));
    if (!own) return game;
    return {
      ...game,
      isFavorite: Boolean(own.favorite),
      isPinned: Boolean(own.isPinned),
      pinnedDate: own.isPinned
        ? (own.pinnedDate ?? game.pinnedDate)
        : game.pinnedDate,
      isHiddenFromOthers: Boolean(own.isHiddenFromOthers),
      isConcealed: Boolean(own.isConcealed),
      collectionIds: own.collectionIds ?? [],
    };
  });

const increase = <Key>(counts: Map<Key, number>, key: Key) =>
  counts.set(key, (counts.get(key) ?? 0) + 1);

export const countLibrary = (games: ProfileLibraryGame[]): LibraryCounts => {
  const collections = new Map<string, number>();
  const stores = new Map<LibraryStore, number>();
  let all = 0;
  let favorites = 0;
  let hidden = 0;

  for (const game of games) {
    if (game.isHiddenFromOthers) {
      hidden += 1;
      continue;
    }
    all += 1;
    if (game.isFavorite) favorites += 1;
    increase(stores, getLibraryStore(game));
    for (const id of game.collectionIds ?? []) increase(collections, id);
  }

  return { all, favorites, hidden, collections, stores };
};

const isShown = (game: ProfileLibraryGame, show: LibraryShow) => {
  if (show === "hidden") return Boolean(game.isHiddenFromOthers);
  if (game.isHiddenFromOthers) return false;
  if (show === "all") return true;
  if (show === "favorites") return game.isFavorite;
  const collectionId = getShownCollectionId(show);
  return Boolean(collectionId && game.collectionIds?.includes(collectionId));
};

const toSearchText = (value: string) =>
  removeDiacritics(value).toLowerCase().trim();

export const buildSearchIndex = (games: ProfileLibraryGame[]) =>
  new Map(games.map((game) => [game, toSearchText(game.title)]));

export const filterLibrary = (
  games: ProfileLibraryGame[],
  searchIndex: ReadonlyMap<ProfileLibraryGame, string>,
  { search, show, store, onlyCompleted }: LibraryFilters
) => {
  const query = toSearchText(search);
  return games.filter(
    (game) =>
      isShown(game, show) &&
      (!store || getLibraryStore(game) === store) &&
      (!onlyCompleted || isLibraryGameCompleted(game)) &&
      (!query || Boolean(searchIndex.get(game)?.includes(query)))
  );
};

const byTitle = (a: UserGame, b: UserGame) => titles.compare(a.title, b.title);

const COMPARE: Record<LibrarySort, (a: UserGame, b: UserGame) => number> = {
  playedRecently: (a, b) =>
    getTime(b.lastTimePlayed) - getTime(a.lastTimePlayed) || byTitle(a, b),
  playtime: (a, b) =>
    b.playTimeInSeconds - a.playTimeInSeconds || byTitle(a, b),
  achievementCount: (a, b) =>
    getCompletion(b) - getCompletion(a) || byTitle(a, b),
  titleAsc: byTitle,
  titleDesc: (a, b) => byTitle(b, a),
};

export const sortLibrary = (
  games: ProfileLibraryGame[],
  sort: LibrarySort,
  {
    keepServerOrder,
    pinnedFirst,
  }: Record<"keepServerOrder" | "pinnedFirst", boolean>
) => {
  const compare = COMPARE[sort];
  return [...games].sort((a, b) => {
    if (pinnedFirst && (a.isPinned || b.isPinned)) {
      if (a.isPinned !== b.isPinned) return a.isPinned ? -1 : 1;
      const newest = getTime(b.pinnedDate) - getTime(a.pinnedDate);
      if (newest) return newest;
    }
    return keepServerOrder ? 0 : compare(a, b);
  });
};

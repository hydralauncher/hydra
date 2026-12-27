import type { Game, GameShop, LibraryGame, ShopAssets } from "@types";

import { HydraApi } from "@main/services";
import { gamesShopAssetsSublevel, gamesSublevel, levelKeys } from "@main/level";
import { fetchRemoteProfileGames } from "@main/services/library-sync/fetch-remote-profile-games";
import { HydraApiError } from "./hydra-api";
import { ipc } from "./ipc";

/** A row of `/profile/games`, with the fields the library needs. */
type ProfileGame = Partial<ShopAssets> & {
  id: string;
  objectId: string;
  shop: GameShop;
  title: string;
  createdAt?: string | null;
  collectionIds?: string[];
  collectionPositions?: Record<string, number>;
  lastTimePlayed: string | null;
  playTimeInMilliseconds?: number;
  playTimeInSeconds?: number;
  hasManuallyUpdatedPlaytime?: boolean;
  isFavorite?: boolean;
  isHiddenFromOthers?: boolean;
  isConcealed?: boolean;
  isPinned?: boolean;
  pinnedDate?: string | null;
  achievementCount?: number;
  unlockedAchievementCount?: number;
  platform?: string | null;
  source?: string | null;
  hasActiveSteamImport?: boolean;
  hasActiveEpicImport?: boolean;
  customLibraryImageUrl?: string | null;
  customLibraryHeroImageUrl?: string | null;
  customLogoImageUrl?: string | null;
  customIconUrl?: string | null;
  canonicalId?: string;
  catalogueGame?: Game["catalogueGame"];
  availableShops?: GameShop[];
};

/** A row of `/profile/custom-games`. Its library image is the cover. */
type CustomGame = Required<
  Pick<
    ProfileGame,
    | "objectId"
    | "title"
    | "iconUrl"
    | "logoImageUrl"
    | "libraryHeroImageUrl"
    | "libraryImageUrl"
    | "lastTimePlayed"
    | "playTimeInSeconds"
    | "hasManuallyUpdatedPlaytime"
    | "isFavorite"
    | "isHiddenFromOthers"
    | "isConcealed"
  >
> & { addedAt: string };

type StoredGame = Game & Partial<ShopAssets>;

const toDate = (value: string | Date | null | undefined) =>
  value ? new Date(value) : null;

const toStoredGame = (remote: ProfileGame): StoredGame => ({
  objectId: remote.objectId,
  shop: remote.shop,
  title: remote.title,
  iconUrl: remote.iconUrl ?? null,
  libraryHeroImageUrl: remote.libraryHeroImageUrl ?? null,
  libraryImageUrl: remote.libraryImageUrl ?? null,
  logoImageUrl: remote.logoImageUrl ?? null,
  logoPosition: remote.logoPosition ?? null,
  coverImageUrl: remote.coverImageUrl ?? null,
  customIconUrl: remote.customIconUrl ?? null,
  customLogoImageUrl: remote.customLogoImageUrl ?? null,
  customHeroImageUrl: remote.customLibraryHeroImageUrl ?? null,
  customCoverImageUrl: remote.customLibraryImageUrl ?? null,
  remoteId: remote.id,
  isDeleted: false,
  playTimeInMilliseconds:
    remote.playTimeInMilliseconds ?? (remote.playTimeInSeconds ?? 0) * 1000,
  lastTimePlayed: toDate(remote.lastTimePlayed),
  addedToLibraryAt: toDate(remote.createdAt),
  source:
    remote.source === "steam" || remote.source === "epic"
      ? remote.source
      : "hydra",
  collectionIds: remote.collectionIds ?? [],
  collectionPositions: remote.collectionPositions ?? {},
  favorite: remote.isFavorite ?? false,
  isHiddenFromOthers: remote.isHiddenFromOthers ?? false,
  isConcealed: remote.isConcealed ?? false,
  isPinned: remote.isPinned ?? false,
  pinnedDate: toDate(remote.pinnedDate),
  achievementCount: remote.achievementCount ?? 0,
  unlockedAchievementCount: remote.unlockedAchievementCount ?? 0,
  hasManuallyUpdatedPlaytime: remote.hasManuallyUpdatedPlaytime ?? false,
  hasActiveSteamImport: remote.hasActiveSteamImport ?? false,
  hasActiveEpicImport: remote.hasActiveEpicImport ?? false,
  platform: remote.platform ?? null,
  canonicalId: remote.canonicalId,
  catalogueGame: remote.catalogueGame,
  availableShops: remote.availableShops,
});

const toStoredCustomGame = ({
  addedAt,
  libraryImageUrl,
  ...game
}: CustomGame): StoredGame => ({
  ...toStoredGame({
    ...game,
    id: "",
    shop: "custom",
    createdAt: addedAt,
    libraryImageUrl: game.iconUrl,
    coverImageUrl: libraryImageUrl,
    customLibraryImageUrl: libraryImageUrl,
  }),
  remoteId: null,
});

const fetchCustomGames = () =>
  HydraApi.get<{ games: CustomGame[] }>("/profile/custom-games")
    .then(({ games }) => games)
    .catch((error) => {
      if (error instanceof HydraApiError && error.status === 404) return [];
      throw error;
    });

const saveCustomGame = (
  objectId: string,
  changes: Partial<
    Pick<CustomGame, "isFavorite" | "isHiddenFromOthers" | "isConcealed">
  >
) =>
  HydraApi.put<CustomGame>(`/profile/custom-games/${objectId}`, changes, {
    needsSubscription: true,
  });

const toLibraryGame = (key: string, game: StoredGame): LibraryGame => ({
  ...game,
  id: key,
});

let syncing: Promise<void> | null = null;

const setSyncing = (value: boolean) =>
  ipc.send("on-remote-library-sync-state", value);

/** Replaces the cached library with the account's Hydra Cloud library. */
export const syncLibrary = () => {
  if (syncing) return syncing;
  if (!HydraApi.isLoggedIn()) return Promise.resolve();

  setSyncing(true);
  syncing = (async () => {
    const [remote, customGames] = await Promise.all([
      fetchRemoteProfileGames<ProfileGame>((path, params) =>
        HydraApi.get<ProfileGame[]>(path, params)
      ),
      fetchCustomGames(),
    ]);
    const unique = new Map<string, StoredGame>();
    for (const game of [
      ...remote.map(toStoredGame),
      ...customGames.map(toStoredCustomGame),
    ]) {
      unique.set(levelKeys.game(game.shop, game.objectId), game);
    }
    await gamesSublevel.clear();
    await gamesSublevel.batch(
      [...unique].map(([key, value]) => ({
        type: "put" as const,
        key,
        value,
      }))
    );
    ipc.send("on-library-batch-complete");
  })().finally(() => {
    syncing = null;
    setSyncing(false);
  });
  return syncing;
};

export const isLibrarySyncing = async () => syncing !== null;

const readLibrary = async (
  collection: "visible" | "hidden" | "all"
): Promise<LibraryGame[]> => {
  const entries = (await gamesSublevel.iterator().all()) as [
    string,
    StoredGame,
  ][];
  return entries
    .filter(
      ([, game]) =>
        !game.isDeleted &&
        (collection === "all" ||
          Boolean(game.isConcealed) === (collection === "hidden"))
    )
    .map(([key, game]) => toLibraryGame(key, game));
};

export const getLibrary = (includeConcealed?: boolean) =>
  readLibrary(includeConcealed ? "all" : "visible");

export const getHiddenLibrary = () => readLibrary("hidden");

const readGame = async (shop: GameShop, objectId: string) =>
  (await gamesSublevel.get(levelKeys.game(shop, objectId))) as
    StoredGame | undefined;

const updateGame = async (
  shop: GameShop,
  objectId: string,
  patch: Partial<StoredGame>
) => {
  const game = await readGame(shop, objectId);
  if (!game) return;
  await gamesSublevel.put(levelKeys.game(shop, objectId), {
    ...game,
    ...patch,
  });
};

export const getGameByObjectId = async (shop: GameShop, objectId: string) => {
  const game = await readGame(shop, objectId);
  return game && !game.isDeleted
    ? toLibraryGame(levelKeys.game(shop, objectId), game)
    : null;
};

export const addGameToLibrary = async (
  shop: GameShop,
  objectId: string,
  title: string,
  platform?: string | null
) => {
  const key = levelKeys.game(shop, objectId);
  const assets = (await gamesShopAssetsSublevel.get(key)) ?? null;
  const response = await HydraApi.post<Partial<ProfileGame>>("/profile/games", {
    objectId,
    shop,
    playTimeInMilliseconds: 0,
    lastTimePlayed: null,
  });
  const existing = await readGame(shop, objectId);
  await gamesSublevel.put(key, {
    ...toStoredGame({
      ...(assets ?? {}),
      ...response,
      id: response?.id ?? "",
      objectId,
      shop,
      title: response?.title ?? assets?.title ?? title,
      lastTimePlayed: response?.lastTimePlayed ?? null,
    }),
    ...(existing ? { favorite: existing.favorite } : {}),
    platform: platform ?? existing?.platform ?? null,
  });
};

export const removeGameFromLibrary = async (
  shop: GameShop,
  objectId: string
) => {
  const game = await readGame(shop, objectId);
  if (!game) return;
  if (shop === "custom") {
    await HydraApi.delete(`/profile/custom-games/${objectId}`);
  } else if (game.remoteId) {
    await HydraApi.delete(`/profile/games/${game.remoteId}`);
  }
  await gamesSublevel.del(levelKeys.game(shop, objectId));
};

const setGameFavorite = async (
  shop: GameShop,
  objectId: string,
  favorite: boolean
) => {
  if (shop === "custom") {
    await saveCustomGame(objectId, { isFavorite: favorite });
  } else {
    await HydraApi.put(
      `/profile/games/${shop}/${objectId}/${favorite ? "favorite" : "unfavorite"}`
    );
  }
  await updateGame(shop, objectId, { favorite });
};

export const addGameToFavorites = (shop: GameShop, objectId: string) =>
  setGameFavorite(shop, objectId, true);

export const removeGameFromFavorites = (shop: GameShop, objectId: string) =>
  setGameFavorite(shop, objectId, false);

export const toggleGamePin = async (
  shop: GameShop,
  objectId: string,
  pin: boolean
) => {
  if (pin) {
    const response = await HydraApi.put<{ pinnedDate?: string | null }>(
      `/profile/games/${shop}/${objectId}/pin`
    );
    await updateGame(shop, objectId, {
      isPinned: true,
      pinnedDate: toDate(response?.pinnedDate) ?? new Date(),
    });
    return;
  }
  await HydraApi.put(`/profile/games/${shop}/${objectId}/unpin`);
  await updateGame(shop, objectId, { isPinned: false, pinnedDate: null });
};

export const assignGameToCollection = async (
  shop: GameShop,
  objectId: string,
  collectionIds: string[]
) => {
  await HydraApi.put(`/profile/games/${shop}/${objectId}/collection`, {
    collectionIds,
  });
  const game = await readGame(shop, objectId);
  if (!game) return;
  const positions = Object.fromEntries(
    Object.entries(game.collectionPositions ?? {}).filter(([id]) =>
      collectionIds.includes(id)
    )
  );
  await gamesSublevel.put(levelKeys.game(shop, objectId), {
    ...game,
    collectionIds,
    collectionPositions: positions,
  });
};

export const removeCollectionFromGames = async (collectionId: string) => {
  await syncing?.catch(() => undefined);
  const entries = (await gamesSublevel.iterator().all()) as [
    string,
    StoredGame,
  ][];
  await gamesSublevel.batch(
    entries
      .filter(([, game]) => game.collectionIds?.includes(collectionId))
      .map(([key, game]) => ({
        type: "put" as const,
        key,
        value: {
          ...game,
          collectionIds: game.collectionIds?.filter(
            (id) => id !== collectionId
          ),
          collectionPositions: Object.fromEntries(
            Object.entries(game.collectionPositions ?? {}).filter(
              ([id]) => id !== collectionId
            )
          ),
        },
      }))
  );
};

type GameVisibility = Pick<CustomGame, "isHiddenFromOthers" | "isConcealed">;

const saveGameVisibility = (
  shop: GameShop,
  objectId: string,
  field: keyof GameVisibility,
  value: boolean
): Promise<GameVisibility> => {
  if (shop === "custom") return saveCustomGame(objectId, { [field]: value });
  const path = `/profile/games/${shop}/${objectId}/${
    field === "isHiddenFromOthers" ? "hide" : "conceal"
  }`;
  return value ? HydraApi.put(path) : HydraApi.delete(path);
};

export const setGameVisibility = async (
  shop: GameShop,
  objectId: string,
  field: keyof GameVisibility,
  value: boolean
) => {
  const saved = await saveGameVisibility(shop, objectId, field, value);
  await updateGame(shop, objectId, {
    isHiddenFromOthers: saved.isHiddenFromOthers,
    isConcealed: saved.isConcealed,
  });
  return saved;
};

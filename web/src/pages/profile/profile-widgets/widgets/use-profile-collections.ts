import { useContext, useEffect, useMemo, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useAppSelector, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { GameCollection } from "@types";
import { gameCover } from "./game-art";
import { useProfileGeneration } from "./use-profile-generation";
import { useWidgetLibrary, type WidgetLibraryGame } from "./use-widget-library";

export interface ProfileCollection extends GameCollection {
  covers: string[];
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

export function useProfileCollections() {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const needsAuth = Boolean(userDetails?.id);
  const library = useWidgetLibrary();
  const ownCount = useAppSelector((state) => state.collections.items.length);
  const generation = useProfileGeneration();
  const [list, setList] = useState<GameCollection[] | null>(null);

  useEffect(() => {
    if (!userId) return undefined;
    let cancelled = false;
    bridge.hydraApi
      .get<GameCollection[]>(`/users/${userId}/collections`, { needsAuth })
      .then((result) => {
        if (!cancelled) setList(result ?? []);
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setList([]);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, needsAuth, ownCount, generation]);

  return useMemo(() => {
    if (!list || !library) return null;
    return list.map((collection) => ({
      ...collection,
      covers: coversOf(library, collection.id),
    }));
  }, [list, library]);
}

import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { GameCollection, UserGame } from "@types";
import { gameCover } from "./game-art";

const LIBRARY_TAKE = 100;

type CollectionGame = UserGame & {
  collectionIds?: string[];
  collectionPositions?: Record<string, number>;
};

export interface ProfileCollection extends GameCollection {
  covers: string[];
}

interface LibraryPage {
  library: CollectionGame[];
}

const coversOf = (games: CollectionGame[], id: string) =>
  games
    .filter((game) => game.collectionIds?.includes(id))
    .sort(
      (a, b) =>
        (a.collectionPositions?.[id] ?? Number.MAX_SAFE_INTEGER) -
        (b.collectionPositions?.[id] ?? Number.MAX_SAFE_INTEGER),
    )
    .map(gameCover)
    .filter((cover): cover is string => Boolean(cover));

export function useProfileCollections() {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const needsAuth = Boolean(userDetails?.id);
  const [collections, setCollections] = useState<ProfileCollection[] | null>(
    null,
  );

  useEffect(() => {
    if (!userId) return undefined;
    let cancelled = false;
    Promise.all([
      bridge.hydraApi.get<GameCollection[]>(`/users/${userId}/collections`, {
        needsAuth,
      }),
      bridge.hydraApi.get<LibraryPage>(
        `/users/${userId}/library?take=${LIBRARY_TAKE}&skip=0`,
        { needsAuth },
      ),
    ])
      .then(([list, page]) => {
        if (cancelled) return;
        const games = page?.library ?? [];
        setCollections(
          (list ?? []).map((collection) => ({
            ...collection,
            covers: coversOf(games, collection.id),
          })),
        );
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setCollections([]);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, needsAuth]);

  return collections;
}

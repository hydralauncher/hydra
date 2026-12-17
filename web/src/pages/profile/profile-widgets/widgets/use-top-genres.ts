import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";

export interface TopGenre {
  genre: string;
  gamesCount: number;
  isOther: boolean;
}

export interface TopGenres {
  items: TopGenre[];
  totalGames: number;
}

export function useTopGenres() {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const needsAuth = Boolean(userDetails?.id);
  const [genres, setGenres] = useState<TopGenres | null>(null);

  useEffect(() => {
    if (!userId) return undefined;
    let cancelled = false;
    bridge.hydraApi
      .get<TopGenres>(`/users/${userId}/genres`, { needsAuth })
      .then((response) => {
        if (!cancelled) {
          setGenres({
            items: response?.items ?? [],
            totalGames: response?.totalGames ?? 0,
          });
        }
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setGenres({ items: [], totalGames: 0 });
      });
    return () => {
      cancelled = true;
    };
  }, [userId, needsAuth]);

  return genres;
}

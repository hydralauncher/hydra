import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { GenresShow } from "./genres-settings-model";

export interface TopGenre {
  genre: string;
  gamesCount: number;
  playTimeInSeconds: number;
  isOther: boolean;
}

export interface TopGenres {
  items: TopGenre[];
  totalGames: number;
  totalPlayTimeInSeconds: number;
}

const EMPTY: TopGenres = {
  items: [],
  totalGames: 0,
  totalPlayTimeInSeconds: 0,
};

export function useTopGenres(by: GenresShow) {
  const { userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const userId = userProfile?.id;
  const needsAuth = Boolean(userDetails?.id);
  const [genres, setGenres] = useState<TopGenres | null>(null);

  useEffect(() => {
    if (!userId) return undefined;
    let cancelled = false;
    bridge.hydraApi
      .get<TopGenres>(`/users/${userId}/genres`, {
        needsAuth,
        params: { by },
      })
      .then((response) => {
        if (!cancelled) {
          setGenres({
            items: response?.items ?? [],
            totalGames: response?.totalGames ?? 0,
            totalPlayTimeInSeconds: response?.totalPlayTimeInSeconds ?? 0,
          });
        }
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setGenres(EMPTY);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, needsAuth, by]);

  return genres;
}

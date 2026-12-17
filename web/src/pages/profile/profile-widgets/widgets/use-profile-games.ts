import { useContext, useMemo } from "react";
import { userProfileContext } from "@renderer/context";
import type { UserGame } from "@types";
import { gameKey } from "./game-art";

export function useProfileGames(): UserGame[] {
  const { userProfile, libraryGames, pinnedGames } =
    useContext(userProfileContext);

  return useMemo(() => {
    const seen = new Set<string>();
    const merged: UserGame[] = [];
    const sources = [
      libraryGames,
      pinnedGames,
      userProfile?.libraryGames ?? [],
      userProfile?.recentGames ?? [],
    ];
    for (const source of sources) {
      for (const game of source) {
        const key = gameKey(game);
        if (seen.has(key)) continue;
        seen.add(key);
        merged.push(game);
      }
    }
    return merged;
  }, [libraryGames, pinnedGames, userProfile]);
}

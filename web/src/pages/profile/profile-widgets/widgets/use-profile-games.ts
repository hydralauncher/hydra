import { useContext, useMemo } from "react";
import { userProfileContext } from "@renderer/context";
import type { UserGame } from "@types";
import { gameKey } from "./game-art";
import { useWidgetLibrary } from "./use-widget-library";

/** The games a widget can show. Custom games stay out: visitors can't open them. */
export function useProfileGames(withLibrary = true): UserGame[] {
  const { userProfile, libraryGames, pinnedGames } =
    useContext(userProfileContext);
  const fullLibrary = useWidgetLibrary(withLibrary);

  return useMemo(() => {
    const seen = new Set<string>();
    const merged: UserGame[] = [];
    const sources = [
      libraryGames,
      pinnedGames,
      userProfile?.libraryGames ?? [],
      userProfile?.recentGames ?? [],
      fullLibrary ?? [],
    ];
    for (const source of sources) {
      for (const game of source) {
        const key = gameKey(game);
        if (game.shop === "custom" || seen.has(key)) continue;
        seen.add(key);
        merged.push(game);
      }
    }
    return merged;
  }, [libraryGames, pinnedGames, userProfile, fullLibrary]);
}

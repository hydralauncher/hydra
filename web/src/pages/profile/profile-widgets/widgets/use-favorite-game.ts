import { useMemo } from "react";
import { gameKey } from "./game-art";
import type { GameRef } from "./favgames-settings-model";
import { useProfileGames } from "./use-profile-games";

export function useFavoriteGame(pick: GameRef | null) {
  const games = useProfileGames();

  return useMemo(() => {
    if (pick) {
      const key = gameKey(pick);
      return games.find((game) => gameKey(game) === key) ?? null;
    }
    return games.find((game) => game.isFavorite) ?? games[0] ?? null;
  }, [games, pick]);
}

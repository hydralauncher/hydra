import { useMemo } from "react";
import type { WidgetSettings } from "../layout/layout-document";
import { gameKey } from "./game-art";
import type { GameRef } from "./favgames-settings-model";
import { seedGameOf, useSeedGames, useWidgetSeed } from "./overview-seed";
import { useProfileGames } from "./use-profile-games";

export function useFavoriteGame(
  pick: GameRef | null,
  widgetId?: string,
  settings?: WidgetSettings
) {
  const seed = useWidgetSeed(widgetId, settings, "favgames");
  const seedGames = useSeedGames();
  const games = useProfileGames(seed === null);

  return useMemo(() => {
    if (seed) return seedGameOf(seedGames, seed.game);
    if (pick) {
      const key = gameKey(pick);
      return games.find((game) => gameKey(game) === key) ?? null;
    }
    return games.find((game) => game.isFavorite) ?? games[0] ?? null;
  }, [games, pick, seed, seedGames]);
}

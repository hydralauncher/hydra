import { useMemo } from "react";
import type { UserGame } from "@types";
import type { WidgetSettings } from "../layout/layout-document";
import { seedGameOf, useSeedGames, useWidgetSeed } from "./overview-seed";
import { readPlatSettings, splitPlatGames } from "./plat-settings-model";
import { useProfileGames } from "./use-profile-games";

const lastPlayed = (game: UserGame) =>
  game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0;

export function useCompletedGames(settings: WidgetSettings, widgetId?: string) {
  const seed = useWidgetSeed(widgetId, settings, "plat");
  const seedGames = useSeedGames();
  const games = useProfileGames(seed === null);
  return useMemo(() => {
    if (seed) {
      const keys = Array.isArray(seed.games) ? seed.games : [];
      const shown = keys.flatMap((key) => {
        const game = seedGameOf(seedGames, key);
        return game ? [game] : [];
      });
      return { shown, hidden: [] as UserGame[] };
    }
    return splitPlatGames(
      games
        .filter(
          (game) =>
            game.achievementCount > 0 &&
            game.unlockedAchievementCount >= game.achievementCount
        )
        .sort((a, b) => lastPlayed(b) - lastPlayed(a)),
      readPlatSettings(settings)
    );
  }, [games, seed, seedGames, settings]);
}

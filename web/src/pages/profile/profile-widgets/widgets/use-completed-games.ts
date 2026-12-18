import { useMemo } from "react";
import type { UserGame } from "@types";
import type { WidgetSettings } from "../layout/layout-document";
import { readPlatSettings, splitPlatGames } from "./plat-settings-model";
import { useProfileGames } from "./use-profile-games";

const lastPlayed = (game: UserGame) =>
  game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0;

export function useCompletedGames(settings: WidgetSettings) {
  const games = useProfileGames();
  return useMemo(
    () =>
      splitPlatGames(
        games
          .filter(
            (game) =>
              game.achievementCount > 0 &&
              game.unlockedAchievementCount >= game.achievementCount
          )
          .sort((a, b) => lastPlayed(b) - lastPlayed(a)),
        readPlatSettings(settings)
      ),
    [games, settings]
  );
}

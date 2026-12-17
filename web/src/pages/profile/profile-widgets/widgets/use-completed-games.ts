import { useMemo } from "react";
import type { UserGame } from "@types";
import { useProfileGames } from "./use-profile-games";

const lastPlayed = (game: UserGame) =>
  game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0;

export function useCompletedGames(): UserGame[] {
  const games = useProfileGames();
  return useMemo(
    () =>
      games
        .filter(
          (game) =>
            game.achievementCount > 0 &&
            game.unlockedAchievementCount >= game.achievementCount,
        )
        .sort((a, b) => lastPlayed(b) - lastPlayed(a)),
    [games],
  );
}

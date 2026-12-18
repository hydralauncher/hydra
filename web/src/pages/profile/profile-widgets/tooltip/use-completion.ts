import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { UserAchievement, UserGame } from "@types";
import { loadGameAchievements } from "../widgets/game-achievements";

const DAY_MS = 86_400_000;

export interface Completion {
  completedAt: Date;
  days: number;
  rarest: { name: string; percentage: number } | null;
}

export function useCompletion(
  userId: string,
  game: UserGame
): Completion | null {
  const { i18n } = useTranslation();
  const [completion, setCompletion] = useState<Completion | null>(null);

  useEffect(() => {
    let cancelled = false;
    loadGameAchievements(userId, game, i18n.language)
      .then((all) => {
        const unlocked = all.filter((achievement) => achievement.unlockTime);
        if (cancelled || unlocked.length === 0) return;
        const times = unlocked.map((achievement) => achievement.unlockTime!);
        const first = Math.min(...times);
        const last = Math.max(...times);
        const rated = unlocked.filter(
          (achievement) =>
            typeof achievement.globalUnlockPercentage === "number"
        );
        const rarest = rated.reduce<UserAchievement | null>(
          (low, achievement) =>
            !low ||
            achievement.globalUnlockPercentage! < low.globalUnlockPercentage!
              ? achievement
              : low,
          null
        );
        setCompletion({
          completedAt: new Date(last),
          days: Math.max(1, Math.ceil((last - first) / DAY_MS)),
          rarest: rarest
            ? {
                name: rarest.displayName,
                percentage: rarest.globalUnlockPercentage!,
              }
            : null,
        });
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [userId, game, i18n.language]);

  return completion;
}

export const formatMonthYear = (date: Date, language: string) =>
  new Intl.DateTimeFormat(language, { month: "short", year: "numeric" }).format(
    date
  );

import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@renderer/hooks";
import {
  SECONDS_PER_HOUR,
  SECONDS_PER_MINUTE,
  type GlobalLeaderboardScope,
  type MetricDefinition,
} from "./global-leaderboard";
import type { Race } from "./rival";
import { useMetricText } from "./use-global-leaderboard-value";

const GAMES_METRIC = "games";
const STREAK_METRIC = "streak";

// The text of a race: where the viewer stands and how far the rival is.
export function useRivalText() {
  const { t } = useTranslation("leaderboards");
  const { numberFormatter } = useFormat();
  const metricText = useMetricText();

  // Hours and minutes: a gap of 20 minutes must not read as "0.3 h".
  const duration = useCallback(
    (seconds: number) => {
      const totalMinutes = Math.max(
        1,
        Math.round(seconds / SECONDS_PER_MINUTE)
      );
      const hours = Math.floor(
        totalMinutes / (SECONDS_PER_HOUR / SECONDS_PER_MINUTE)
      );
      const minutes = totalMinutes % (SECONDS_PER_HOUR / SECONDS_PER_MINUTE);
      if (hours === 0) return t("duration_minutes", { minutes });
      if (minutes === 0) {
        return t("value_hours", { amount: numberFormatter.format(hours) });
      }
      return t("duration_hours_minutes", {
        hours: numberFormatter.format(hours),
        minutes,
      });
    },
    [numberFormatter, t]
  );

  const title = useCallback(
    (metric: MetricDefinition) =>
      metric.id === GAMES_METRIC
        ? t("rival_games_played")
        : metricText.label(metric),
    [metricText, t]
  );

  const value = useCallback(
    (metric: MetricDefinition, amount: number) =>
      metric.valueType === "duration"
        ? duration(amount)
        : metricText.format(metric, amount),
    [duration, metricText]
  );

  // An amount inside a sentence, which names the unit the board leaves out.
  const amount = useCallback(
    (metric: MetricDefinition, gap: number) =>
      metric.valueType === "duration"
        ? duration(gap)
        : t(`insight_amount_${metric.id}`, {
            count: gap,
            amount: numberFormatter.format(gap),
            defaultValue: metricText.format(metric, gap),
          }),
    [duration, metricText, numberFormatter, t]
  );

  const unit = useCallback(
    (metric: MetricDefinition, count: number) =>
      metric.id === STREAK_METRIC
        ? t("days_unit", { count })
        : t(`rival_unit_${metric.id}`, { count, defaultValue: "" }),
    [t]
  );

  const place = useCallback(
    (race: Race, scope: GlobalLeaderboardScope) => {
      const total = numberFormatter.format(race.total);
      if (scope === "friends") {
        return t("rival_place_friends", {
          rank: numberFormatter.format(race.rank),
          total,
        });
      }
      if (race.topPercent !== null) {
        return t("rival_place_top", {
          percent: numberFormatter.format(race.topPercent),
          total,
        });
      }
      return t("rival_place_players", {
        rank: numberFormatter.format(race.rank),
        total,
      });
    },
    [numberFormatter, t]
  );

  const raceLine = useCallback(
    (race: Race, metric: MetricDefinition) => {
      const gap = amount(metric, race.gap);
      const name = race.rival?.user?.displayName ?? "";

      switch (race.kind) {
        case "alone":
          return t("rival_race_alone");
        case "unranked":
          return t(`insight_unranked_${metric.id}`, {
            defaultValue: t("insight_unranked"),
          });
        case "outside":
          return t("rival_race_outside", { amount: gap });
        case "tie":
          return t("rival_race_tied", { name });
        case "lead":
          return t("rival_race_ahead", { amount: gap, name });
        case "behind":
          return t("rival_race_behind", { amount: gap, name });
        default:
          return "";
      }
    },
    [amount, t]
  );

  const ordinal = useCallback(
    (rank: number) => t("ordinal", { rank: numberFormatter.format(rank) }),
    [numberFormatter, t]
  );

  return useMemo(
    () => ({ duration, title, value, amount, unit, place, raceLine, ordinal }),
    [duration, title, value, amount, unit, place, raceLine, ordinal]
  );
}

export type RivalText = ReturnType<typeof useRivalText>;

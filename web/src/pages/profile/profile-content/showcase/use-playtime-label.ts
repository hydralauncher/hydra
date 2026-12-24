import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { MAX_MINUTES_TO_SHOW_IN_PLAYTIME } from "@renderer/constants";
import { useFormat } from "@renderer/hooks";

export function usePlaytimeLabel() {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();

  return useCallback(
    (playTimeInSeconds: number) => {
      const minutes = playTimeInSeconds / 60;

      return minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME
        ? t("game_minutes", { amount: formatNumber(minutes) })
        : t("game_hours", { amount: formatNumber(minutes / 60) });
    },
    [formatNumber, t]
  );
}

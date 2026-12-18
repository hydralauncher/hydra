import { useCallback } from "react";
import { useTranslation } from "react-i18next";

const MINUTE = 60;
const HOUR = 3600;
const DAY = 86400;

const UNITS: readonly [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", DAY * 365],
  ["month", DAY * 30],
  ["week", DAY * 7],
  ["day", DAY],
  ["hour", HOUR],
  ["minute", MINUTE],
];

export function useNowTime() {
  const { t, i18n } = useTranslation("user_profile");

  const relative = useCallback(
    (date: Date) => {
      const seconds = Math.max(0, (Date.now() - date.getTime()) / 1000);
      const formatter = new Intl.RelativeTimeFormat(i18n.language, {
        numeric: "auto",
      });
      const [unit, size] =
        UNITS.find(([, unitSize]) => seconds >= unitSize) ??
        UNITS[UNITS.length - 1];
      return formatter.format(-Math.floor(seconds / size), unit);
    },
    [i18n.language]
  );

  const duration = useCallback(
    (millis: number) => {
      const totalMinutes = Math.max(1, Math.floor(millis / 60000));
      const hours = Math.floor(totalMinutes / 60);
      const minutes = totalMinutes % 60;
      if (hours === 0) return t("widget_duration_minutes", { minutes });
      if (minutes === 0) return t("widget_duration_hours", { hours });
      return t("widget_duration_hours_minutes", { hours, minutes });
    },
    [t]
  );

  return { relative, duration };
}

import { useTranslation } from "react-i18next";

const MILLISECONDS_PER_MINUTE = 60 * 1000;
const MINUTES_PER_HOUR = 60;

export function useResetLabels() {
  const { t, i18n } = useTranslation("user_profile");

  const formatDailyReset = (resetsAt: string, now: number) => {
    const total = Math.max(
      1,
      Math.floor((Date.parse(resetsAt) - now) / MILLISECONDS_PER_MINUTE)
    );
    const hours = Math.floor(total / MINUTES_PER_HOUR);
    const minutes = String(total % MINUTES_PER_HOUR);
    return t("missions_resets_in", {
      time: t("countdown_short", {
        hours,
        minutes: hours > 0 ? minutes.padStart(2, "0") : minutes,
      }),
    });
  };

  const formatWeeklyReset = (resetsAt: string) => {
    const reset = new Date(resetsAt);
    return t("missions_resets_on", {
      day: new Intl.DateTimeFormat(i18n.language, { weekday: "long" }).format(
        reset
      ),
      time: new Intl.DateTimeFormat(i18n.language, {
        hour: "2-digit",
        minute: "2-digit",
      }).format(reset),
    });
  };

  return { formatDailyReset, formatWeeklyReset };
}

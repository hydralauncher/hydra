import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { WidgetEmpty } from "./widget-empty";

export function PlaytimeWidget() {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userStats } = useContext(userProfileContext);
  const label = t("widget_playtime_name");

  if (!userStats) {
    return <WidgetEmpty label={label} text={t("widget_playtime_empty")} />;
  }

  const hours = Math.round(userStats.totalPlayTimeInSeconds.value / 3600);

  return (
    <div className="w__in">
      <span className="lbl">{label}</span>
      <span className="sp" />
      <span className="big">
        {t("widget_hours_unit", { hours: formatNumber(hours) })}
      </span>
      <span className="meta">
        {t("widget_playtime_library", {
          count: userStats.libraryCount,
          formatted: formatNumber(userStats.libraryCount),
        })}
      </span>
    </div>
  );
}

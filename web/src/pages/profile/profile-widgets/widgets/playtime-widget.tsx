import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { ClockIcon } from "@primer/octicons-react";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { WidgetEmpty } from "./widget-empty";

export function PlaytimeWidget() {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userStats } = useContext(userProfileContext);

  if (!userStats) {
    return (
      <WidgetEmpty
        icon={<ClockIcon size={20} />}
        text={t("widget_playtime_empty")}
      />
    );
  }

  const hours = Math.round(userStats.totalPlayTimeInSeconds.value / 3600);

  return (
    <div className="playtime-widget">
      <span className="playtime-widget__label widget-label">
        {t("widget_playtime_name")}
      </span>
      <strong className="playtime-widget__value">
        {t("widget_hours_unit", { hours: formatNumber(hours) })}
      </strong>
      <span className="playtime-widget__hint">
        {t("widget_playtime_library", {
          count: userStats.libraryCount,
          formatted: formatNumber(userStats.libraryCount),
        })}
      </span>
    </div>
  );
}

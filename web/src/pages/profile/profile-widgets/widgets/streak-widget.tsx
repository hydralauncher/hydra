import { useContext } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { FlameIcon } from "@renderer/components/gamification/gamification-icons";
import { userProfileContext } from "@renderer/context";
import { buildStreakDays } from "../../missions-tab/streak-days";
import { useHighlight } from "./highlight-context";
import { WidgetEmpty } from "./widget-empty";
import "./widget-text.scss";
import "./streak-widget.scss";

export function StreakWidget() {
  const { t, i18n } = useTranslation("user_profile");
  const { userProfile } = useContext(userProfileContext);
  const highlight = useHighlight();
  const streak = userProfile?.loginStreak;
  const label = t("widget_streak_name");

  if (!streak) {
    return <WidgetEmpty label={label} text={t("widget_streak_empty")} />;
  }

  const weekday = new Intl.DateTimeFormat(i18n.language, {
    weekday: "narrow",
    timeZone: "UTC",
  });
  const days = buildStreakDays(streak);

  return (
    <div className="streak">
      <span className="widget-text__label">{label}</span>
      <div className="streak__group">
        <div className="streak__top">
          <span className="streak__flame">
            <FlameIcon days={streak.current} size={24} tint={highlight} />
          </span>
          <b className="streak__count">
            {streak.current}
            <small>{t("widget_streak_days", { count: streak.current })}</small>
          </b>
        </div>
        <div className="streak__week">
          {days.map((day, index) => (
            <span
              key={day.date.toISOString()}
              className={cn("streak__day", {
                "streak__day--lit": day.isLit,
                "streak__day--today": day.isToday,
              })}
              style={
                { "--k": index / (days.length - 1) } as React.CSSProperties
              }
            >
              <i />
              <em>{weekday.format(day.date)}</em>
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}

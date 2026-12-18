import { useTranslation } from "react-i18next";
import cn from "classnames";
import { buildStreakDays } from "../../missions-tab/streak-days";
import { useProfileGamification } from "../../use-profile-gamification";
import { useHighlight } from "./highlight-context";
import { StreakFlame } from "./streak-flame";
import { WidgetEmpty } from "./widget-empty";
import "./widget-text.scss";
import "./streak-widget.scss";

export function StreakWidget() {
  const { t, i18n } = useTranslation("user_profile");
  const { loginStreak: streak } = useProfileGamification();
  const highlight = useHighlight();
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
            <StreakFlame days={streak.current} size={40} accent={highlight} />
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
                "streak__day--lit": index < streak.current,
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

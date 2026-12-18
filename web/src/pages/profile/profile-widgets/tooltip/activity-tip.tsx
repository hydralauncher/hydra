import { useTranslation } from "react-i18next";
import { ClockIcon } from "@primer/octicons-react";
import type { PlayActivityGame } from "../../../leaderboards/global-leaderboard";

const MAX_GAME_ROWS = 3;
const GAME_ICON_SIZE = 13;
const SECONDS_PER_MINUTE = 60;
const MINUTES_PER_HOUR = 60;

interface ActivityTipProps {
  date: Date;
  seconds: number;
  games: PlayActivityGame[];
}

function useDuration(seconds: number) {
  const { t } = useTranslation("user_profile");
  if (seconds <= 0) return t("widget_tip_no_session");
  const total = Math.max(1, Math.round(seconds / SECONDS_PER_MINUTE));
  const hours = Math.floor(total / MINUTES_PER_HOUR);
  const minutes = total % MINUTES_PER_HOUR;
  return hours > 0
    ? t("widget_tip_session_hours", { hours, minutes })
    : t("widget_tip_session_minutes", { minutes });
}

export function ActivityTip({
  date,
  seconds,
  games,
}: Readonly<ActivityTipProps>) {
  const { i18n } = useTranslation();
  const duration = useDuration(seconds);
  const shown = games.slice(0, MAX_GAME_ROWS);
  const rest = games.length - shown.length;
  const day = new Intl.DateTimeFormat(i18n.language, {
    weekday: "short",
    day: "numeric",
    month: "short",
    year: "numeric",
    timeZone: "UTC",
  }).format(date);

  return (
    <>
      <div className="cursor-tip__plat">
        <div>
          <b>{day}</b>
          <span>{duration}</span>
        </div>
      </div>
      {shown.length > 0 && (
        <div className="cursor-tip__stats cursor-tip__games">
          {shown.map((game) => (
            <div key={game.title}>
              {game.iconUrl ? (
                <img src={game.iconUrl} alt="" />
              ) : (
                <ClockIcon size={GAME_ICON_SIZE} />
              )}
              <span>{game.title}</span>
            </div>
          ))}
          {rest > 0 && <span className="cursor-tip__more">+{rest}</span>}
        </div>
      )}
    </>
  );
}

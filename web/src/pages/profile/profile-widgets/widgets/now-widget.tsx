import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { ClockIcon } from "@primer/octicons-react";
import { Play } from "lucide-react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useDate, useFormat } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { GameLink } from "./game-link";
import { useNowGame } from "./use-now-game";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./now-widget.scss";

export function NowWidget({ size, isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { formatDistance } = useDate();
  const now = useNowGame();
  const { isMe } = useContext(userProfileContext);

  if (!now) {
    return (
      <WidgetEmpty label={t("widget_now_name")} text={t("widget_now_empty")} />
    );
  }

  const { game, isLive, art, icon, playSeconds, lastPlayed } = now;
  const isBig = size.h >= 2;
  const isOne = size.w === 1 && size.h === 1;
  const meta = isLive
    ? t("widget_now_playing")
    : lastPlayed &&
      t("widget_now_last_played_ago", {
        ago: formatDistance(lastPlayed, new Date(), { addSuffix: true }),
      });

  const openGame = () => {
    if (!isEditing)
      void bridge.openGameInMainWindow(buildGameDetailsPath(game));
  };

  return (
    <>
      <GameLink
        game={game}
        isEditing={isEditing}
        className={cn("now", {
          "now--big": isBig,
          "now--one": isOne,
          "now--play": isMe,
        })}
      >
        {art && <img className="now__bg" src={art} alt="" draggable={false} />}
        {isLive && (
          <span className="now__pill">
            <i />
            {t("widget_now_playing")}
          </span>
        )}
        <div className="now__panel">
          {icon && (
            <img className="now__icon" src={icon} alt="" draggable={false} />
          )}
          <div className="now__text">
            <b>{game.title}</b>
            {isBig && meta && <span className="now__meta">{meta}</span>}
            {playSeconds !== null && (
              <span className="now__stat">
                <ClockIcon size={14} />
                <em>
                  {t("widget_hours_short", {
                    hours: formatNumber(Math.round(playSeconds / 3600)),
                  })}
                </em>
                {t("widget_now_total")}
              </span>
            )}
          </div>
        </div>
      </GameLink>
      {isMe && (
        <button
          type="button"
          className={cn("now-play", {
            "now-play--big": isBig,
            "now-play--one": isOne,
          })}
          aria-label={t("widget_now_play", { title: game.title })}
          title={t("widget_now_play", { title: game.title })}
          tabIndex={isEditing ? -1 : undefined}
          onClick={openGame}
        >
          <Play fill="currentColor" />
        </button>
      )}
    </>
  );
}

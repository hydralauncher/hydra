import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { ClockIcon, DeviceDesktopIcon } from "@primer/octicons-react";
import { userProfileContext } from "@renderer/context";
import { useAppSelector, useFormat } from "@renderer/hooks";
import { GameLink } from "./game-link";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export function NowWidget({ isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile, isMe } = useContext(userProfileContext);
  const gameRunning = useAppSelector((state) => state.gameRunning.gameRunning);

  const current = isMe && gameRunning ? gameRunning : userProfile?.currentGame;
  const recent = userProfile?.recentGames[0];
  const game = current ?? recent;

  if (!game) {
    return (
      <WidgetEmpty
        icon={<DeviceDesktopIcon size={20} />}
        text={t("widget_now_empty")}
      />
    );
  }

  const isPlaying = Boolean(current);
  const assets = game as {
    libraryHeroImageUrl?: string | null;
    libraryImageUrl?: string | null;
    coverImageUrl?: string | null;
  };
  const art =
    assets.libraryHeroImageUrl ??
    assets.libraryImageUrl ??
    assets.coverImageUrl ??
    null;
  const hours = recent && !current ? recent.playTimeInSeconds / 3600 : null;

  return (
    <GameLink
      game={game}
      isEditing={isEditing}
      className={`now-widget${isPlaying ? " now-widget--live" : ""}`}
    >
      {art && (
        <img
          className="now-widget__art"
          src={art}
          alt=""
          loading="lazy"
          draggable={false}
        />
      )}
      <span className="now-widget__badge">
        {isPlaying ? t("widget_now_playing") : t("widget_now_last_played")}
      </span>
      <div className="now-widget__info">
        <strong className="now-widget__title">{game.title}</strong>
        {hours !== null && (
          <span className="now-widget__meta">
            <ClockIcon size={12} />
            {t("widget_hours_total", {
              hours: formatNumber(Math.round(hours)),
            })}
          </span>
        )}
      </div>
    </GameLink>
  );
}

import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { ClockIcon, StarFillIcon, TrophyIcon } from "@primer/octicons-react";
import { useFormat } from "@renderer/hooks";
import { GameLink } from "./game-link";
import { gameCardArt, gameKey, gameLogo } from "./game-art";
import { readFavSettings } from "./fav-settings-model";
import { useProfileGames } from "./use-profile-games";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export function FavWidget({ settings, isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const config = readFavSettings(settings);
  const games = useProfileGames();

  const game = useMemo(() => {
    if (config.game) {
      const key = gameKey(config.game);
      return games.find((candidate) => gameKey(candidate) === key) ?? null;
    }
    return games.find((candidate) => candidate.isFavorite) ?? null;
  }, [config.game, games]);

  if (!game) {
    return (
      <WidgetEmpty
        icon={<StarFillIcon size={20} />}
        text={t(isEditing ? "widget_fav_empty_owner" : "widget_fav_empty")}
      />
    );
  }

  const art = gameCardArt(game, config.art);
  const logo = config.title === "logo" ? gameLogo(game) : null;
  const hours = Math.round(game.playTimeInSeconds / 3600);

  return (
    <GameLink
      game={game}
      isEditing={isEditing}
      className={`fav-widget fav-widget--${config.style}`}
    >
      {art && (
        <img
          className="fav-widget__art"
          src={art}
          alt=""
          loading="lazy"
          draggable={false}
        />
      )}
      <span className="fav-widget__label widget-label">
        {t("widget_fav_label")}
      </span>
      <div className="fav-widget__info">
        {logo ? (
          <img className="fav-widget__logo" src={logo} alt={game.title} />
        ) : (
          <strong className="fav-widget__title">{game.title}</strong>
        )}
        {config.stats && (
          <span className="fav-widget__stats">
            <span>
              <ClockIcon size={12} />
              {t("widget_hours_short", { hours: formatNumber(hours) })}
            </span>
            {game.achievementCount > 0 && (
              <span>
                <TrophyIcon size={12} />
                {game.unlockedAchievementCount}/{game.achievementCount}
              </span>
            )}
          </span>
        )}
      </div>
    </GameLink>
  );
}

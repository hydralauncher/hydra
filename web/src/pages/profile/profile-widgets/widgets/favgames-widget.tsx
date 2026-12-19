import { useTranslation } from "react-i18next";
import { ClockIcon, TrophyIcon } from "@primer/octicons-react";
import cn from "classnames";
import { useFormat } from "@renderer/hooks";
import type { UserGame } from "@types";
import { ArtMedia } from "./art-media";
import { GameLink } from "./game-link";
import { gameCover, gameHero, gameLogo } from "./game-art";
import { readFavgamesSettings } from "./favgames-settings-model";
import { useFavoriteGame } from "./use-favorite-game";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./favgames-widget.scss";

function GameStats({ game }: Readonly<{ game: UserGame }>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const hours = Math.round(game.playTimeInSeconds / 3600);

  return (
    <span className="fav__stats">
      <span title={t("widget_playtime_name")}>
        <ClockIcon size={16} />
        {t("widget_hours_short", { hours: formatNumber(hours) })}
      </span>
      {game.achievementCount > 0 && (
        <span title={t("widget_achievements_title")}>
          <TrophyIcon size={16} />
          {game.unlockedAchievementCount}/{game.achievementCount}
        </span>
      )}
    </span>
  );
}

export function FavgamesWidget({
  widgetId,
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const config = readFavgamesSettings(settings);
  const game = useFavoriteGame(config.game, widgetId, settings);

  if (!game) {
    return (
      <WidgetEmpty
        label={t("widget_favgames_name")}
        text={t(isEditing ? "widget_fav_empty_owner" : "widget_fav_empty")}
      />
    );
  }

  const isTall = size.w < size.h;
  const art = isTall
    ? (config.cover ?? gameCover(game))
    : (config.hero ?? gameHero(game));
  const logo = config.title === "logo" ? gameLogo(game) : null;
  const tag = <span className="fav__tag">{t("widget_favgames_name")}</span>;
  const stats = config.stats && <GameStats game={game} />;

  if (config.style === "card") {
    return (
      <GameLink
        game={game}
        isEditing={isEditing}
        className={cn("fav fav--card", { "fav--tall": isTall })}
      >
        <div className="fav__art">
          {art && <ArtMedia src={art} />}
          {tag}
          {logo && <img className="fav__logo" src={logo} alt={game.title} />}
        </div>
        <div className="fav__meta">
          <b>{game.title}</b>
          {stats}
        </div>
      </GameLink>
    );
  }

  return (
    <GameLink
      game={game}
      isEditing={isEditing}
      className={cn("fav fav--art", { "fav--tall": isTall })}
    >
      {art && <ArtMedia className="fav__bg" src={art} />}
      <div className="fav__fade" />
      {tag}
      <div className="fav__text">
        {logo ? (
          <img className="fav__logo" src={logo} alt={game.title} />
        ) : (
          <h2 className="widget-text__title fav__title">{game.title}</h2>
        )}
        {stats}
      </div>
    </GameLink>
  );
}

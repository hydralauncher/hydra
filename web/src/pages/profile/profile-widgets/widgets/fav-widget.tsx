import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { ClockIcon, HeartFillIcon, TrophyIcon } from "@primer/octicons-react";
import cn from "classnames";
import { useFormat } from "@renderer/hooks";
import { GameLink } from "./game-link";
import { gameCover, gameHero, gameKey, gameLogo } from "./game-art";
import { readFavSettings } from "./fav-settings-model";
import { useProfileGames } from "./use-profile-games";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export function FavWidget({
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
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
        flush
        label={t("widget_fav_name")}
        text={t(isEditing ? "widget_fav_empty_owner" : "widget_fav_empty")}
      />
    );
  }

  const tall = size.w < size.h;
  const blur = config.style === "blur";
  const cover = gameCover(game);
  const art = blur || tall ? cover : gameHero(game);
  const logo = config.title === "logo" ? gameLogo(game) : null;
  const hours = Math.round(game.playTimeInSeconds / 3600);
  const tag = (
    <span className="fav__tag">
      <HeartFillIcon size={12} />
      {t("widget_fav_label")}
    </span>
  );
  const stats = config.stats && (
    <span className="fav__st">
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

  if (config.style === "card") {
    return (
      <GameLink
        game={game}
        isEditing={isEditing}
        className={cn("favc", { "fav--tall": tall })}
      >
        <div className="favc__art">
          {art && <img src={art} alt="" loading="lazy" draggable={false} />}
          {tag}
          {logo && <img className="favc__logo" src={logo} alt={game.title} />}
        </div>
        <div className="favc__meta">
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
      className={cn("fav", blur ? "fav--blur" : "fav--art", {
        "fav--tall": tall,
      })}
    >
      {art && (
        <img
          className="fav__bg"
          src={art}
          alt=""
          loading="lazy"
          draggable={false}
        />
      )}
      <div className="fav__fade" />
      {blur && cover && (
        <img className="fav__cv" src={cover} alt="" draggable={false} />
      )}
      {tag}
      <div className="fav__tx">
        {logo ? (
          <img className="fav__logo" src={logo} alt={game.title} />
        ) : (
          <h2 className="ttl fav__t">{game.title}</h2>
        )}
        {stats}
      </div>
    </GameLink>
  );
}

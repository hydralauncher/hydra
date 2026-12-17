import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { HeartFillIcon } from "@primer/octicons-react";
import { GameLink } from "./game-link";
import { gameCardArt, gameKey } from "./game-art";
import { useProfileGames } from "./use-profile-games";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export function FavGamesWidget({ size, isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const games = useProfileGames();
  const capacity = size.w * size.h;
  const favorites = useMemo(
    () => games.filter((game) => game.isFavorite).slice(0, capacity),
    [games, capacity]
  );

  if (favorites.length === 0) {
    return (
      <WidgetEmpty
        icon={<HeartFillIcon size={20} />}
        text={t("widget_favgames_empty")}
      />
    );
  }

  return (
    <div
      className="favgames-widget"
      style={{
        gridTemplateColumns: `repeat(${size.w}, minmax(0, 1fr))`,
        gridTemplateRows: `repeat(${size.h}, minmax(0, 1fr))`,
      }}
    >
      {favorites.map((game) => {
        const art = gameCardArt(game);
        return (
          <GameLink
            key={gameKey(game)}
            game={game}
            isEditing={isEditing}
            className="favgames-widget__tile"
          >
            {art && <img src={art} alt="" loading="lazy" draggable={false} />}
            <span className="favgames-widget__name">{game.title}</span>
          </GameLink>
        );
      })}
    </div>
  );
}

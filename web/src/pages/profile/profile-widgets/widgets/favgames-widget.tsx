import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { GameLink } from "./game-link";
import { gameCover, gameKey } from "./game-art";
import { useProfileGames } from "./use-profile-games";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

const WIDE_COVERS = 10;
const COVERS = 6;

export function FavGamesWidget({ size, isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const games = useProfileGames();
  const capacity = size.w >= 4 ? WIDE_COVERS : COVERS;
  const favorites = useMemo(
    () => games.filter((game) => game.isFavorite).slice(0, capacity),
    [games, capacity]
  );
  const label = t("widget_favgames_name");

  if (favorites.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_favgames_empty")} />;
  }

  return (
    <div className="w__in w__in--covers">
      <span className="lbl">{label}</span>
      <div className="covers">
        {favorites.map((game) => {
          const art = gameCover(game);
          return (
            <GameLink
              key={gameKey(game)}
              game={game}
              isEditing={isEditing}
              className="covers__item"
            >
              {art && (
                <img
                  src={art}
                  alt={game.title}
                  title={game.title}
                  loading="lazy"
                  draggable={false}
                />
              )}
            </GameLink>
          );
        })}
      </div>
    </div>
  );
}

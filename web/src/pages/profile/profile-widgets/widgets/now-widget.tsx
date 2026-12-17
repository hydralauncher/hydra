import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useAppSelector, useFormat } from "@renderer/hooks";
import { GameLink } from "./game-link";
import { gameHero, gameKey } from "./game-art";
import { useProfileGames } from "./use-profile-games";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export function NowWidget({ isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile, isMe } = useContext(userProfileContext);
  const gameRunning = useAppSelector((state) => state.gameRunning.gameRunning);
  const games = useProfileGames();

  const current = isMe && gameRunning ? gameRunning : userProfile?.currentGame;
  const recent = userProfile?.recentGames[0];
  const game = current ?? recent;

  if (!game) {
    return (
      <WidgetEmpty
        flush
        label={t("widget_now_name")}
        text={t("widget_now_empty")}
      />
    );
  }

  const assets = game as {
    libraryHeroImageUrl?: string | null;
    libraryImageUrl?: string | null;
    coverImageUrl?: string | null;
  };
  const owned = games.find((candidate) => gameKey(candidate) === gameKey(game));
  const art =
    assets.libraryHeroImageUrl ??
    (owned ? gameHero(owned) : null) ??
    assets.coverImageUrl ??
    assets.libraryImageUrl ??
    null;
  const seconds =
    owned?.playTimeInSeconds ??
    (recent && gameKey(recent) === gameKey(game)
      ? recent.playTimeInSeconds
      : null);
  const chips: string[] = [];
  if (seconds !== null) {
    chips.push(
      t("widget_now_hours_played", {
        hours: formatNumber(Math.round(seconds / 3600)),
      })
    );
  }
  if (owned && owned.achievementCount > 0) {
    chips.push(
      t("widget_now_achievements", {
        unlocked: owned.unlockedAchievementCount,
        total: owned.achievementCount,
      })
    );
  }

  return (
    <GameLink game={game} isEditing={isEditing} className="now">
      {art && (
        <img
          className="w__bg"
          src={art}
          alt=""
          loading="lazy"
          draggable={false}
        />
      )}
      <div className="w__fade" />
      <div className="w__pad">
        <span className="lbl">
          {current ? t("widget_now_playing") : t("widget_now_last_played")}
        </span>
        <h2 className="ttl">{game.title}</h2>
        {chips.length > 0 && (
          <div className="chips">
            {chips.map((chip) => (
              <span key={chip} className="chip">
                {chip}
              </span>
            ))}
          </div>
        )}
      </div>
    </GameLink>
  );
}

import { useHeroPrefetch } from "@renderer/hooks/use-hero-prefetch";
import { DownloadIcon, PeopleIcon } from "@primer/octicons-react";
import { Link, type LinkProps } from "react-router";
import type { GameStats, ShopAssets } from "@types";

import EpicLogo from "@renderer/assets/epic-integration-logo.svg?react";
import SteamLogo from "@renderer/assets/steam-logo.svg?react";

import "./game-card.scss";

import { useTranslation } from "react-i18next";
import { Badge } from "../badge/badge";
import { StarRating } from "../star-rating/star-rating";
import { useCallback, useState } from "react";
import { useFormat } from "@renderer/hooks";
import { buildGameDetailsPath } from "@renderer/helpers";

import { bridge } from "@renderer/platform";
export interface GameCardProps extends Omit<LinkProps, "to"> {
  game: ShopAssets;
}

const shopIcon = {
  steam: <SteamLogo className="game-card__shop-icon" />,
  epic: <EpicLogo className="game-card__shop-icon" />,
};

export function GameCard({ game, ...props }: GameCardProps) {
  const { t } = useTranslation("game_card");

  const [stats, setStats] = useState<GameStats | null>(null);

  const prefetch = useHeroPrefetch(game.shop, game.objectId);

  const handleHover = useCallback(() => {
    prefetch.onMouseEnter();
    if (!stats) {
      bridge.getGameStats(game.objectId, game.shop).then((stats) => {
        setStats(stats);
      });
    }
  }, [game, stats, prefetch]);

  const { numberFormatter } = useFormat();

  return (
    <Link
      data-track="game_card"
      {...props}
      to={buildGameDetailsPath(game)}
      className="game-card"
      onMouseEnter={handleHover}
      onMouseLeave={prefetch.onMouseLeave}
      onFocus={handleHover}
      onBlur={prefetch.onMouseLeave}
    >
      <div className="game-card__backdrop">
        {/* The title is in the card's text, so the cover adds nothing. */}
        <img
          src={game.libraryImageUrl ?? undefined}
          alt=""
          className="game-card__cover"
          loading="lazy"
        />

        <div className="game-card__content">
          <div className="game-card__title-container">
            {shopIcon[game.shop]}
            <p className="game-card__title">{game.title}</p>
          </div>

          {game.downloadSources.length > 0 ? (
            <ul className="game-card__download-options">
              {game.downloadSources.slice(0, 3).map((sourceName) => (
                <li key={sourceName}>
                  <Badge>{sourceName}</Badge>
                </li>
              ))}
              {game.downloadSources.length > 3 && (
                <li>
                  <Badge>
                    +{game.downloadSources.length - 3}{" "}
                    {t("game_card:available", {
                      count: game.downloadSources.length - 3,
                    })}
                  </Badge>
                </li>
              )}
            </ul>
          ) : (
            <p className="game-card__no-download-label">{t("no_downloads")}</p>
          )}

          <div className="game-card__specifics">
            <div className="game-card__specifics-item">
              <DownloadIcon />
              <span>
                {stats ? numberFormatter.format(stats.downloadCount) : "…"}
              </span>
            </div>
            <div className="game-card__specifics-item">
              <PeopleIcon />
              <span>
                {stats ? numberFormatter.format(stats.playerCount) : "…"}
              </span>
            </div>
            <div className="game-card__specifics-item">
              <StarRating rating={stats?.averageScore || null} size={14} />
            </div>
          </div>
        </div>
      </div>
    </Link>
  );
}

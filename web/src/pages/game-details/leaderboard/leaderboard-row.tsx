import { buildProfilePath } from "@shared";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import {
  Avatar,
  getRankTier,
  isMedalTier,
  RankFrameRing,
  RankMedal,
} from "@renderer/components";
import { LEADERBOARD_ROW_BANNER_IMAGE_SIZE } from "@renderer/constants";
import { useProcessedImage } from "@renderer/hooks";
import type { LeaderboardRow as LeaderboardRowData } from "./game-leaderboard";

export interface LeaderboardRowProps {
  row: LeaderboardRowData;
  value: string;
  showProgress?: boolean;
  // A control beside the row (the row itself is a link, so it cannot hold
  // one). `reserveAction` keeps the same right padding on rows without it.
  action?: React.ReactNode;
  reserveAction?: boolean;
  // The game page card: a metal strip on the top 3 instead of the medal and frame.
  strip?: boolean;
  // With `strip`: a medal on the top 3, or only the number, instead of the
  // metal strip.
  stripRank?: "metal" | "medal" | "number";
  subtitle?: React.ReactNode;
}

export function LeaderboardRow({
  row,
  value,
  showProgress = true,
  action,
  reserveAction = false,
  strip = false,
  stripRank = "metal",
  subtitle,
}: Readonly<LeaderboardRowProps>) {
  const { t } = useTranslation("leaderboard");
  const { entry, isViewer, gapBefore, progress } = row;
  const tier = getRankTier(entry.rank);
  const banner = useProcessedImage(
    entry.user.backgroundImageUrl,
    LEADERBOARD_ROW_BANNER_IMAGE_SIZE
  );

  return (
    <li className="leaderboard-row__item">
      {gapBefore && (
        <div className="leaderboard-row__gap" aria-hidden="true">
          <span />
          <span />
          <span />
        </div>
      )}

      <div className="leaderboard-row__line">
        <Link
          to={buildProfilePath(entry.user.id)}
          className={cn("leaderboard-row", {
            "leaderboard-row--with-action": action || reserveAction,
            "leaderboard-row--viewer": isViewer,
            "leaderboard-row--banner": banner,
            "leaderboard-row--strip": strip,
            [`rank-frame rank-frame--${tier}`]: !strip && isMedalTier(tier),
          })}
          style={
            banner
              ? ({
                  "--leaderboard-row-banner": `url(${JSON.stringify(banner)})`,
                } as React.CSSProperties)
              : undefined
          }
          aria-current={isViewer ? "true" : undefined}
        >
          {!strip && isMedalTier(tier) && <RankFrameRing />}
          {strip && stripRank !== "metal" && (
            <span className="leaderboard-row__strip leaderboard-row__strip--plain">
              {stripRank === "medal" || !isMedalTier(tier) ? (
                <RankMedal rank={entry.rank} highlighted={isViewer} />
              ) : (
                <span className="rank-medal__number rank-medal__number--top10">
                  {entry.rank}
                </span>
              )}
            </span>
          )}
          {strip && stripRank === "metal" && (
            <span
              className={cn("leaderboard-row__strip", {
                [`leaderboard-row__strip--${tier}`]: isMedalTier(tier),
              })}
              role={isMedalTier(tier) ? "img" : undefined}
              aria-label={isMedalTier(tier) ? t(`medal_${tier}`) : undefined}
            >
              <span className="leaderboard-row__strip-number">
                {entry.rank}
              </span>
            </span>
          )}
          {!strip && (
            <span className="leaderboard-row__rank">
              <RankMedal rank={entry.rank} highlighted={isViewer} />
            </span>
          )}

          <Avatar
            size={strip ? 40 : 36}
            src={entry.user.profileImageUrl}
            alt={entry.user.displayName}
          />

          <span className="leaderboard-row__body">
            <span className="leaderboard-row__name-line">
              <span className="leaderboard-row__name">
                {entry.user.displayName}
              </span>
              {isViewer && (
                <span className="leaderboard-row__you">{t("you")}</span>
              )}
            </span>

            {subtitle && (
              <span className="leaderboard-row__subtitle">{subtitle}</span>
            )}

            {showProgress && (
              <span className="leaderboard-row__progress" aria-hidden="true">
                <span
                  className="leaderboard-row__progress-fill"
                  style={{ width: `${progress}%` }}
                />
              </span>
            )}
          </span>

          <span className="leaderboard-row__value">{value}</span>
        </Link>
        {action && <span className="leaderboard-row__action">{action}</span>}
      </div>
    </li>
  );
}

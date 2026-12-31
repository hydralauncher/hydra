import { useContext, useEffect, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ClockIcon, TrophyIcon } from "@primer/octicons-react";
import { Award } from "lucide-react";
import HydraIcon from "@renderer/assets/icons/hydra.svg?react";
import { Link } from "@renderer/components";
import { GameVisibilityBadge } from "@renderer/components/game-visibility-badge/game-visibility-badge";
import { MAX_MINUTES_TO_SHOW_IN_PLAYTIME } from "@renderer/constants";
import { userProfileContext } from "@renderer/context";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useDate, useFormat, useUserDetails } from "@renderer/hooks";
import { useSubscription } from "@renderer/hooks/use-subscription";
import { CaptureGameIcon } from "../profile-content/showcase/capture-game-icon";
import { gameIcon, gameKey } from "../profile-widgets/widgets/game-art";
import { ProfileDialog } from "./profile-dialog";
import { ProfileDialogScroll } from "./profile-dialog-scroll";
import type { HydraCloudFeature } from "@types";
import "./stats-dialog.scss";

interface StatProps {
  icon: ReactNode;
  label: string;
  value: string;
  topPercentile?: number;
}

function Stat({ icon, label, value, topPercentile }: Readonly<StatProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <li className="stats-dialog__stat">
      <span className="stats-dialog__label">
        {icon}
        {label}
      </span>
      <span className="stats-dialog__value">
        <b>{value}</b>
        {topPercentile !== undefined && (
          <span
            className="stats-dialog__rank"
            title={t("ranking_updated_weekly")}
          >
            {t("top_percentile", { percentile: topPercentile })}
          </span>
        )}
      </span>
    </li>
  );
}

interface LockedStatProps {
  icon: ReactNode;
  label: string;
  offer: string;
  onOpen: () => void;
}

function LockedStat({ icon, label, offer, onOpen }: Readonly<LockedStatProps>) {
  return (
    <li className="stats-dialog__stat">
      <span className="stats-dialog__label">
        {icon}
        {label}
      </span>
      <button
        type="button"
        data-track="cloud_open"
        className="stats-dialog__offer"
        onClick={onOpen}
      >
        {offer}
      </button>
    </li>
  );
}

export function StatsDialog({ onClose }: Readonly<{ onClose: () => void }>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { formatDistance } = useDate();
  const { showHydraCloudModal } = useSubscription();
  const { userDetails } = useUserDetails();
  const { userProfile, userStats, isMe, getUserStats } =
    useContext(userProfileContext);

  useEffect(() => {
    void getUserStats(undefined, true);
  }, [getUserStats]);

  const openCloud = (feature: HydraCloudFeature) => {
    onClose();
    showHydraCloudModal(feature);
  };

  const formatPlayTime = (seconds: number) => {
    const minutes = seconds / 60;
    return minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME
      ? t("amount_minutes", { amount: minutes.toFixed(0) })
      : t("amount_hours", { amount: formatNumber(minutes / 60) });
  };

  const achievements = userStats?.unlockedAchievementSum;
  const points = userStats?.achievementsPointsEarnedSum;
  const karma = isMe ? userDetails?.karma : userProfile?.karma;
  const recentGames = userProfile?.recentGames ?? [];

  return (
    <ProfileDialog
      className="stats-dialog"
      title={t("stats_and_activity")}
      onClose={onClose}
    >
      <ProfileDialogScroll className="stats-dialog__content">
        <ul className="stats-dialog__stats" aria-busy={!userStats}>
          {!userStats &&
            Array.from({ length: 4 }, (_, index) => (
              <li
                key={index}
                className="stats-dialog__stat stats-dialog__stat--waiting"
              />
            ))}
          {userStats && (
            <Stat
              icon={<ClockIcon size={14} />}
              label={t("total_play_time")}
              value={formatPlayTime(userStats.totalPlayTimeInSeconds.value)}
              topPercentile={userStats.totalPlayTimeInSeconds.topPercentile}
            />
          )}
          {points && (
            <Stat
              icon={<HydraIcon width={16} height={16} />}
              label={t("earned_points")}
              value={formatNumber(points.value)}
              topPercentile={points.topPercentile}
            />
          )}
          {userStats && !points && isMe && (
            <LockedStat
              icon={<HydraIcon width={16} height={16} />}
              label={t("earned_points")}
              offer={t("show_points_on_profile")}
              onOpen={() => openCloud("achievements-points")}
            />
          )}
          {achievements !== undefined && (
            <Stat
              icon={<TrophyIcon size={14} />}
              label={t("achievements_unlocked")}
              value={formatNumber(achievements)}
            />
          )}
          {userStats && achievements === undefined && isMe && (
            <LockedStat
              icon={<TrophyIcon size={14} />}
              label={t("achievements_unlocked")}
              offer={t("show_achievements_on_profile")}
              onOpen={() => openCloud("achievements")}
            />
          )}
          {userStats && karma !== undefined && karma !== null && (
            <Stat
              icon={<Award size={16} />}
              label={t("karma")}
              value={formatNumber(karma)}
            />
          )}
        </ul>

        <h4 className="stats-dialog__heading profile-dialog__heading">
          {t("activity")}
        </h4>
        {recentGames.length === 0 && (
          <div className="profile-dialog__empty">
            {t("no_recent_activity_title")}
            {isMe && <p>{t("no_recent_activity_description")}</p>}
          </div>
        )}
        {recentGames.map((game) => (
          <Link
            key={gameKey(game)}
            data-track="game_card"
            to={buildGameDetailsPath(game)}
            className="stats-dialog__game"
          >
            <CaptureGameIcon title={game.title} iconUrl={gameIcon(game)} />
            <span className="stats-dialog__game-text">
              <span className="stats-dialog__game-title">
                <b>{game.title}</b>
                <GameVisibilityBadge
                  variant="plain"
                  isHiddenFromOthers={game.isHiddenFromOthers}
                  isConcealed={game.isConcealed}
                />
              </span>
              {game.lastTimePlayed && (
                <span>
                  {t("last_time_played", {
                    period: formatDistance(
                      new Date(game.lastTimePlayed),
                      new Date(),
                      { addSuffix: true }
                    ),
                  })}
                </span>
              )}
            </span>
            <span className="stats-dialog__time">
              {formatPlayTime(game.playTimeInSeconds || 0)}
            </span>
          </Link>
        ))}
      </ProfileDialogScroll>
    </ProfileDialog>
  );
}

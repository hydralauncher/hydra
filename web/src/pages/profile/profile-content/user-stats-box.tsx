import { useCallback, useContext } from "react";
import { userProfileContext } from "@renderer/context";
import { useTranslation } from "react-i18next";
import { useFormat, useUserDetails } from "@renderer/hooks";
import { MAX_MINUTES_TO_SHOW_IN_PLAYTIME } from "@renderer/constants";
import HydraIcon from "@renderer/assets/icons/hydra.svg?react";
import { useSubscription } from "@renderer/hooks/use-subscription";
import { ClockIcon, TrophyIcon } from "@primer/octicons-react";
import { Award } from "lucide-react";
import "./user-stats-box.scss";

interface UserStatsBoxProps {
  hasGroupedAchievements?: boolean;
}

export function UserStatsBox({
  hasGroupedAchievements = false,
}: Readonly<UserStatsBoxProps>) {
  const { showHydraCloudModal } = useSubscription();
  const { userStats, isMe, userProfile } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const { t } = useTranslation("user_profile");
  const { numberFormatter } = useFormat();

  const formatPlayTime = useCallback(
    (playTimeInSeconds: number) => {
      const seconds = playTimeInSeconds;
      const minutes = seconds / 60;

      if (minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME) {
        return t("amount_minutes", {
          amount: minutes.toFixed(0),
        });
      }

      const hours = minutes / 60;
      return t("amount_hours", { amount: numberFormatter.format(hours) });
    },
    [numberFormatter, t]
  );

  if (!userStats) return null;

  const karma = isMe ? userDetails?.karma : userProfile?.karma;
  const hasKarma = karma !== undefined && karma !== null;

  return (
    <div className="user-stats__box">
      <ul className="user-stats__list">
        {(isMe || userStats.unlockedAchievementSum !== undefined) && (
          <li className="user-stats__list-item">
            <h3 className="user-stats__list-title">
              {t("achievements_unlocked")}
            </h3>
            {userStats.unlockedAchievementSum !== undefined ? (
              <div className="user-stats__stats-row">
                <p className="user-stats__list-description">
                  <TrophyIcon />{" "}
                  {hasGroupedAchievements
                    ? numberFormatter.format(userStats.unlockedAchievementSum)
                    : userStats.unlockedAchievementSum}{" "}
                  {t("achievements")}
                </p>
              </div>
            ) : (
              <button
                data-track="cloud_open"
                type="button"
                onClick={() => showHydraCloudModal("achievements")}
                className="user-stats__link"
              >
                <small className="user-stats__link--warning">
                  {t("show_achievements_on_profile")}
                </small>
              </button>
            )}
          </li>
        )}

        {(isMe || userStats.achievementsPointsEarnedSum !== undefined) && (
          <li className="user-stats__list-item">
            <h3 className="user-stats__list-title">{t("earned_points")}</h3>
            {userStats.achievementsPointsEarnedSum !== undefined ? (
              <div className="user-stats__stats-row">
                <p className="user-stats__list-description">
                  <HydraIcon width={20} height={20} />
                  {numberFormatter.format(
                    userStats.achievementsPointsEarnedSum.value
                  )}
                </p>
                <p title={t("ranking_updated_weekly")}>
                  {t("top_percentile", {
                    percentile:
                      userStats.achievementsPointsEarnedSum.topPercentile,
                  })}
                </p>
              </div>
            ) : (
              <button
                data-track="cloud_open"
                type="button"
                onClick={() => showHydraCloudModal("achievements-points")}
                className="user-stats__link"
              >
                <small className="user-stats__link--warning">
                  {t("show_points_on_profile")}
                </small>
              </button>
            )}
          </li>
        )}

        <li className="user-stats__list-item">
          <h3 className="user-stats__list-title">{t("total_play_time")}</h3>
          <div className="user-stats__stats-row">
            <p className="user-stats__list-description">
              <ClockIcon />
              {formatPlayTime(userStats.totalPlayTimeInSeconds.value)}
            </p>
            <p title={t("ranking_updated_weekly")}>
              {t("top_percentile", {
                percentile: userStats.totalPlayTimeInSeconds.topPercentile,
              })}
            </p>
          </div>
        </li>

        {hasKarma && karma !== undefined && karma !== null && (
          <li className="user-stats__list-item user-stats__list-item--karma">
            <h3 className="user-stats__list-title">{t("karma")}</h3>
            <div className="user-stats__stats-row">
              <p className="user-stats__list-description">
                <Award size={20} /> {numberFormatter.format(karma)}{" "}
                {t("karma_count")}
              </p>
            </div>
          </li>
        )}
      </ul>
    </div>
  );
}

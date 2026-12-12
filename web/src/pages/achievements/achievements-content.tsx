import { setHeaderTitle } from "@renderer/features";
import { useAppDispatch, useUserDetails } from "@renderer/hooks";
import { useContext, useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  buildGameDetailsPath,
  formatDownloadProgress,
  isGameCompleted,
} from "@renderer/helpers";
import {
  LockIcon,
  PeopleIcon,
  PersonIcon,
  TrophyIcon,
  XIcon,
} from "@primer/octicons-react";
import { gameDetailsContext } from "@renderer/context";
import type { ComparedAchievements } from "@types";
import {
  getComparedOwnerUnlockedNames,
  getComparedTargetAchievements,
} from "@shared";
import { Button, Link, ProgressBar } from "@renderer/components";
import { ComparedAchievementList } from "./compared-achievement-list";
import { AchievementList } from "./achievement-list";
import { useSubscription } from "@renderer/hooks/use-subscription";
import HydraIcon from "@renderer/assets/icons/hydra.svg?react";
import "./achievements-content.scss";

interface UserInfo {
  id: string;
  displayName: string;
  profileImageUrl: string | null;
  totalAchievementCount: number;
  unlockedAchievementCount: number;
}

interface AchievementsContentProps {
  otherUser: UserInfo | null;
  comparedAchievements: ComparedAchievements | null;
  isComparing: boolean;
  onComparingChange: (isComparing: boolean) => void;
}

interface AchievementSummaryProps {
  user: UserInfo;
  isComparison?: boolean;
}

function AchievementSummary({ user, isComparison }: AchievementSummaryProps) {
  const { t } = useTranslation("achievement");
  const { userDetails, hasActiveSubscription } = useUserDetails();
  const { showHydraCloudModal } = useSubscription();

  const getProfileImage = (
    user: Pick<UserInfo, "profileImageUrl" | "displayName">
  ) => {
    return (
      <div className="achievements-content__profile-avatar">
        {user.profileImageUrl ? (
          <img
            className="achievements-content__profile-avatar-image"
            src={user.profileImageUrl}
            alt={user.displayName}
          />
        ) : (
          <PersonIcon size={24} />
        )}
      </div>
    );
  };

  if (isComparison && userDetails?.id == user.id && !hasActiveSubscription) {
    return (
      <div className="achievements-content__comparison">
        <div className="achievements-content__comparison__container">
          <LockIcon size={24} />
          <h3>
            <button
              data-track="cloud_open"
              className="achievements-content__comparison__container__subscription-required-button"
              onClick={() => showHydraCloudModal("achievements")}
            >
              {t("subscription_needed")}
            </button>
          </h3>
        </div>
        <div className="achievements-content__comparison__blured-avatar">
          {getProfileImage(user)}
          <h1>{user.displayName}</h1>
        </div>
      </div>
    );
  }

  const isCompleted = isGameCompleted(
    user.totalAchievementCount,
    user.unlockedAchievementCount
  );

  return (
    <div className="achievements-content__user-summary">
      {getProfileImage(user)}
      <div className="achievements-content__user-summary__container">
        <h1>{user.displayName}</h1>
        <div className="achievements-content__user-summary__container__stats">
          <div className="achievements-content__user-summary__container__stats__trophy-count">
            {!isCompleted && <TrophyIcon size={13} />}
            <span>
              {user.unlockedAchievementCount} / {user.totalAchievementCount}
            </span>
          </div>

          <span
            className={`achievements-content__user-summary__container__stats__percentage${isCompleted ? " achievements-content__user-summary__container__stats__percentage--completed" : ""}`}
          >
            {isCompleted ? (
              <TrophyIcon size={13} />
            ) : (
              formatDownloadProgress(
                user.totalAchievementCount > 0
                  ? user.unlockedAchievementCount / user.totalAchievementCount
                  : 0
              )
            )}
          </span>
        </div>
        <ProgressBar
          now={user.unlockedAchievementCount}
          max={user.totalAchievementCount}
          label={t("achievement_progress", {
            unlockedCount: user.unlockedAchievementCount,
            totalCount: user.totalAchievementCount,
          })}
          completed={isCompleted}
          trackClassName="achievements-content__user-summary__container__stats__progress-track"
          barClassName="achievements-content__user-summary__container__stats__progress-bar"
        />
      </div>
    </div>
  );
}

export function AchievementsContent({
  otherUser,
  comparedAchievements,
  isComparing,
  onComparingChange,
}: AchievementsContentProps) {
  const { t } = useTranslation("achievement");
  const { gameTitle, objectId, shop, game, shopDetails, achievements } =
    useContext(gameDetailsContext);
  const dispatch = useAppDispatch();

  const { userDetails, hasActiveSubscription } = useUserDetails();
  const { showHydraCloudModal } = useSubscription();

  const handleCompareClick = () => {
    if (!isComparing && !hasActiveSubscription) {
      showHydraCloudModal("achievements");
      return;
    }

    onComparingChange(!isComparing);
  };

  useEffect(() => {
    dispatch(setHeaderTitle(gameTitle));
  }, [dispatch, gameTitle]);

  const otherUserAchievements = useMemo(
    () =>
      comparedAchievements
        ? getComparedTargetAchievements(comparedAchievements)
        : [],
    [comparedAchievements]
  );

  const viewerUnlockedNames = useMemo(
    () =>
      comparedAchievements
        ? getComparedOwnerUnlockedNames(comparedAchievements)
        : new Set<string>(),
    [comparedAchievements]
  );

  // Earned points sit in the hero panel. Comparing shows each user's points
  // in the comparison grid instead.
  const pointsSummary = useMemo(() => {
    if (otherUser) {
      if (isComparing || !comparedAchievements) return null;

      return {
        earned: comparedAchievements.target.achievementsPointsEarnedSum,
        total: comparedAchievements.achievementsPointsTotal,
      };
    }

    if (!achievements) return null;

    return achievements.reduce(
      (sum, achievement) => ({
        earned:
          sum.earned + (achievement.unlocked ? (achievement.points ?? 0) : 0),
        total: sum.total + (achievement.points ?? 0),
      }),
      { earned: 0, total: 0 }
    );
  }, [achievements, comparedAchievements, isComparing, otherUser]);

  const heroImage =
    game?.customHeroImageUrl || shopDetails?.assets?.libraryHeroImageUrl || "";

  const logoImage =
    game?.customLogoImageUrl || shopDetails?.assets?.logoImageUrl || "";

  if (!objectId || !shop || !gameTitle || !userDetails) return null;

  return (
    <div className="achievements-content">
      <section className="achievements-content__hero" aria-label={gameTitle}>
        {heroImage && (
          <img
            src={heroImage}
            className="achievements-content__hero-image"
            alt=""
            aria-hidden="true"
          />
        )}

        <div className="achievements-content__hero-top">
          <Link
            className="achievements-content__game-link"
            to={buildGameDetailsPath({
              shop,
              objectId,
              title: gameTitle,
            })}
          >
            {logoImage ? (
              <img
                src={logoImage}
                className="achievements-content__game-logo"
                alt={gameTitle}
              />
            ) : (
              <span className="achievements-content__game-title">
                {gameTitle}
              </span>
            )}
          </Link>

          {otherUser && (
            <Button
              theme="outline"
              className="achievements-content__compare-button"
              onClick={handleCompareClick}
            >
              {isComparing ? <XIcon size={16} /> : <PeopleIcon size={16} />}
              {isComparing ? t("stop_comparing") : t("compare_with_me")}
            </Button>
          )}
        </div>

        <div className="achievements-content__hero-panel">
          <div className="achievements-content__summaries">
            {(!otherUser || isComparing) && (
              <AchievementSummary
                user={{
                  ...userDetails,
                  totalAchievementCount: comparedAchievements
                    ? comparedAchievements.owner.totalAchievementCount
                    : achievements!.length,
                  unlockedAchievementCount: comparedAchievements
                    ? comparedAchievements.owner.unlockedAchievementCount
                    : achievements!.filter(
                        (achievement) => achievement.unlocked
                      ).length,
                }}
                isComparison={otherUser !== null}
              />
            )}

            {otherUser && <AchievementSummary user={otherUser} />}
          </div>

          {pointsSummary && <AchievementPointsSummary {...pointsSummary} />}
        </div>
      </section>

      {otherUser && isComparing && (
        <ComparedAchievementList
          achievements={comparedAchievements!}
          owner={userDetails}
          target={otherUser}
        />
      )}

      {otherUser && !isComparing && (
        <AchievementList
          achievements={otherUserAchievements}
          viewerUnlockedNames={viewerUnlockedNames}
        />
      )}

      {!otherUser && <AchievementList achievements={achievements!} />}
    </div>
  );
}

/**
 * Earned and total Hydra points. Without Hydra Cloud the numbers stay hidden
 * and the block opens the subscription modal.
 */
function AchievementPointsSummary({
  earned,
  total,
}: Readonly<{ earned: number; total: number }>) {
  const { t, i18n } = useTranslation("achievement");
  const { hasActiveSubscription } = useUserDetails();
  const { showHydraCloudModal } = useSubscription();
  const formatPoints = (value: number) =>
    new Intl.NumberFormat(i18n.language).format(value);

  if (!hasActiveSubscription) {
    return (
      <button
        data-track="cloud_open"
        type="button"
        className="achievements-content__points achievements-content__points--locked"
        title={t("how_to_earn_achievements_points")}
        onClick={() => showHydraCloudModal("achievements-points")}
      >
        <span className="achievements-content__points-label">
          {t("points_earned")}
        </span>
        <span className="achievements-content__points-value">
          <HydraIcon className="achievements-content__points-icon" />
          ??? / ???
        </span>
      </button>
    );
  }

  return (
    <div className="achievements-content__points">
      <span className="achievements-content__points-label">
        {t("points_earned")}
      </span>
      <span className="achievements-content__points-value">
        <HydraIcon className="achievements-content__points-icon" />
        {formatPoints(earned)} / {formatPoints(total)}
      </span>
    </div>
  );
}

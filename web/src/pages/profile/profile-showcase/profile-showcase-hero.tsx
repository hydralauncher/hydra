import { useCallback, useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, CopyIcon } from "@primer/octicons-react";
import Skeleton from "react-loading-skeleton";
import { userProfileContext } from "@renderer/context";
import { Avatar, FullscreenMediaModal, Link } from "@renderer/components";
import { GameVisibilityBadge } from "@renderer/components/game-visibility-badge/game-visibility-badge";
import { buildGameDetailsPath } from "@renderer/helpers";
import {
  useAppSelector,
  useGamificationProgress,
  useToast,
} from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { ProfileGamificationPills } from "../profile-hero/profile-gamification-pills";
import { CursorTip } from "../profile-widgets/tooltip/cursor-tip";
import { TipEnabledContext } from "../profile-widgets/tooltip/use-tip";
import { ProfileBio } from "./profile-bio";
import { ShowcaseFlame } from "./showcase-flame";
import "./profile-showcase.scss";

const COPIED_FEEDBACK_MS = 1200;
const LEVEL_BAR_HEIGHT_PX = 6;
const PILL_RADIUS_PX = 8;

interface ProfileShowcaseHeroProps {
  accent: string | null;
  isEditing: boolean;
}

export function ProfileShowcaseHero({
  accent,
  isEditing,
}: Readonly<ProfileShowcaseHeroProps>) {
  return (
    <TipEnabledContext.Provider value={!isEditing}>
      <ProfileShowcaseHeroContent accent={accent} />
    </TipEnabledContext.Provider>
  );
}

function ProfileShowcaseHeroContent({
  accent,
}: Readonly<{ accent: string | null }>) {
  const [showFullscreenAvatar, setShowFullscreenAvatar] = useState(false);
  const [isCopied, setIsCopied] = useState(false);
  const { isMe, userProfile, heroBackground, backgroundImage } =
    useContext(userProfileContext);
  const { gameRunning } = useAppSelector((state) => state.gameRunning);
  const { refreshProgress } = useGamificationProgress();
  const { showSuccessToast } = useToast();
  const { t } = useTranslation("user_profile");

  useEffect(() => {
    if (isMe) void refreshProgress();
  }, [isMe, refreshProgress]);

  useEffect(() => {
    if (!isCopied) return;
    const timeout = window.setTimeout(
      () => setIsCopied(false),
      COPIED_FEEDBACK_MS
    );
    return () => window.clearTimeout(timeout);
  }, [isCopied]);

  const copyUserId = useCallback(() => {
    if (!userProfile?.id) return;
    void bridge.clipboard.writeText(userProfile.id);
    setIsCopied(true);
    showSuccessToast(t("friend_code_copied"));
  }, [showSuccessToast, t, userProfile?.id]);

  const currentGame = useMemo(() => {
    if (isMe && gameRunning) return gameRunning;
    return userProfile?.currentGame ?? null;
  }, [isMe, userProfile, gameRunning]);

  const currentGameIcon = currentGame
    ? (currentGame.customIconUrl ?? currentGame.iconUrl)
    : null;

  return (
    <section className="profile-showcase-hero">
      <CursorTip />
      <FullscreenMediaModal
        visible={showFullscreenAvatar}
        onClose={() => setShowFullscreenAvatar(false)}
        src={userProfile?.profileImageUrl}
        alt={userProfile?.displayName}
      />

      <div
        className="profile-showcase-hero__banner"
        style={{ background: backgroundImage ? undefined : heroBackground }}
      >
        {backgroundImage && <img src={backgroundImage} alt="" />}
        <div className="profile-showcase-hero__fade" />
      </div>

      <div className="profile-showcase-hero__head">
        <button
          type="button"
          className="profile-showcase-hero__avatar"
          onClick={() => setShowFullscreenAvatar(true)}
          disabled={!userProfile?.profileImageUrl}
        >
          <Avatar
            size={160}
            alt={userProfile?.displayName}
            src={userProfile?.profileImageUrl}
          />
        </button>

        <div className="profile-showcase-hero__text">
          {userProfile ? (
            <div className="profile-showcase-hero__name-row">
              <h1
                className="profile-showcase-hero__name"
                onMouseEnter={({ currentTarget }) => {
                  currentTarget.title =
                    currentTarget.scrollWidth > currentTarget.clientWidth
                      ? userProfile.displayName
                      : "";
                }}
              >
                {userProfile.displayName}
              </h1>

              <button
                type="button"
                data-track="profile_copy_code"
                className="profile-showcase-hero__copy"
                onClick={copyUserId}
                title={isCopied ? t("copied") : t("copy_friend_code")}
                aria-label={t("copy_friend_code")}
              >
                {isCopied ? <CheckIcon size={16} /> : <CopyIcon size={16} />}
              </button>
            </div>
          ) : (
            <Skeleton width={220} height={40} />
          )}

          {userProfile?.bio && <ProfileBio text={userProfile.bio} />}

          {currentGame && (
            <div className="profile-showcase-hero__playing">
              {currentGameIcon && (
                <img
                  src={currentGameIcon}
                  alt=""
                  className="profile-showcase-hero__playing-icon"
                />
              )}
              <span>{t("playing_label")}</span>
              <Link
                to={buildGameDetailsPath(currentGame)}
                className="profile-showcase-hero__playing-title"
              >
                {currentGame.title}
              </Link>
              <GameVisibilityBadge
                isHiddenFromOthers={
                  "isHiddenFromOthers" in currentGame &&
                  currentGame.isHiddenFromOthers === true
                }
              />
            </div>
          )}

          <ProfileGamificationPills
            showCoins={false}
            accent={accent}
            barHeight={LEVEL_BAR_HEIGHT_PX}
            fireCornerRadius={PILL_RADIUS_PX}
            flameIcon={ShowcaseFlame}
            hideEmptyStreak
          />
        </div>
      </div>
    </section>
  );
}

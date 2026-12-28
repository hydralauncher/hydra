import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { CheckIcon, CopyIcon } from "@primer/octicons-react";
import Skeleton from "react-loading-skeleton";
import { userProfileContext } from "@renderer/context";
import { Avatar, FullscreenMediaModal, Link } from "@renderer/components";
import { FrameArt } from "@renderer/components/gamification";
import { GameVisibilityBadge } from "@renderer/components/game-visibility-badge/game-visibility-badge";
import { buildGameDetailsPath } from "@renderer/helpers";
import {
  useAppSelector,
  useGamificationProgress,
  useToast,
} from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { getBackgroundSettings } from "../profile-background/profile-background";
import { ProfilePageBackground } from "../profile-background/profile-page-background";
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
  actions: ReactNode;
}

export function ProfileShowcaseHero({
  accent,
  isEditing,
  actions,
}: Readonly<ProfileShowcaseHeroProps>) {
  return (
    <TipEnabledContext.Provider value={!isEditing}>
      <ProfileShowcaseHeroContent accent={accent} actions={actions} />
    </TipEnabledContext.Provider>
  );
}

function ProfileShowcaseHeroContent({
  accent,
  actions,
}: Readonly<Omit<ProfileShowcaseHeroProps, "isEditing">>) {
  const [showFullscreenAvatar, setShowFullscreenAvatar] = useState(false);
  const [isCopied, setIsCopied] = useState(false);
  const { isMe, userProfile, heroBackground, backgroundImage } =
    useContext(userProfileContext);
  const equippedFrame = userProfile?.equippedFrame ?? null;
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

  const { mode, dim, blur } = getBackgroundSettings(userProfile);
  const isFullPage = mode === "PAGE" && Boolean(backgroundImage);

  return (
    <section
      className={cn("profile-showcase-hero", {
        "profile-showcase-hero--full-page": isFullPage,
      })}
    >
      <CursorTip />
      <FullscreenMediaModal
        visible={showFullscreenAvatar}
        onClose={() => setShowFullscreenAvatar(false)}
        src={userProfile?.profileImageUrl}
        alt={userProfile?.displayName}
      />

      {isFullPage ? (
        <ProfilePageBackground src={backgroundImage} dim={dim} blur={blur} />
      ) : (
        <div
          className="profile-showcase-hero__banner"
          style={{ background: backgroundImage ? undefined : heroBackground }}
        >
          {backgroundImage && <img src={backgroundImage} alt="" />}
          <div className="profile-showcase-hero__fade" />
        </div>
      )}

      <div className="profile-showcase-hero__head">
        <button
          type="button"
          className={cn("profile-showcase-hero__avatar", {
            "profile-showcase-hero__avatar--framed": equippedFrame,
          })}
          onClick={() => setShowFullscreenAvatar(true)}
          disabled={!userProfile?.profileImageUrl}
        >
          <Avatar
            size={104}
            alt={userProfile?.displayName}
            src={userProfile?.profileImageUrl}
          />
          {equippedFrame && (
            <span className="profile-showcase-hero__frame">
              <FrameArt key={equippedFrame.key} frame={equippedFrame} />
            </span>
          )}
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
            <Skeleton width={200} height={34} />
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

        {actions}
      </div>
    </section>
  );
}

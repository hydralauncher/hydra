import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type PointerEvent,
  type ReactNode,
} from "react";
import cn from "classnames";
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
import { AdjustedImage } from "../profile-edit/adjusted-image";
import { bannerVariant, dragImage } from "../profile-edit/image-adjust";
import { ImageAdjustControl } from "../profile-edit/image-adjust-control";
import {
  useProfileBackground,
  useProfileDraft,
} from "../profile-edit/profile-draft";
import { ProfileHeroFields } from "../profile-edit/profile-hero-fields";
import { ProfileMediaButton } from "../profile-edit/profile-media-button";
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
const NO_DRAG = "button, label, input, textarea";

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
      <ProfileShowcaseHeroContent
        accent={accent}
        isEditing={isEditing}
        actions={actions}
      />
    </TipEnabledContext.Provider>
  );
}

function ProfileShowcaseHeroContent({
  accent,
  isEditing,
  actions,
}: Readonly<ProfileShowcaseHeroProps>) {
  const [showFullscreenAvatar, setShowFullscreenAvatar] = useState(false);
  const [isCopied, setIsCopied] = useState(false);
  const { isMe, userProfile, heroBackground } = useContext(userProfileContext);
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

  const {
    mode,
    settings,
    image,
    adjustable: adjustableBanner,
  } = useProfileBackground();
  const { images, adjustable, adjust, openMedia, isSaving } = useProfileDraft();
  const canDragBanner =
    isEditing &&
    openMedia === "banner" &&
    adjustableBanner !== null &&
    mode !== "NONE" &&
    !isSaving;
  const canDragPhoto =
    isEditing && openMedia === "avatar" && adjustable.avatar && !isSaving;

  const handlePhotoDrag = (event: PointerEvent) => {
    if (!canDragPhoto || !adjustable.avatar || event.button !== 0) return;
    if ((event.target as HTMLElement).closest("[data-media]")) return;
    dragImage("avatar", adjustable.avatar, event, (next) =>
      adjust("avatar", next)
    );
  };

  const handleBannerDrag = (event: PointerEvent) => {
    if (!canDragBanner || !adjustableBanner || event.button !== 0) return;
    if ((event.target as HTMLElement).closest(NO_DRAG)) return;
    dragImage("banner", adjustableBanner, event, (next) =>
      adjust("banner", next)
    );
  };

  return (
    <section
      className={cn(
        "profile-showcase-hero",
        `profile-showcase-hero--${mode.toLowerCase()}`,
        {
          "profile-showcase-hero--editing": isEditing,
          "profile-showcase-hero--grab": canDragBanner,
        }
      )}
      onPointerDown={handleBannerDrag}
    >
      <CursorTip />
      <FullscreenMediaModal
        visible={showFullscreenAvatar}
        onClose={() => setShowFullscreenAvatar(false)}
        src={userProfile?.profileImageUrl}
        alt={userProfile?.displayName}
      />

      {mode === "PAGE" && image && (
        <ProfilePageBackground
          src={image}
          adjustable={adjustableBanner}
          settings={settings}
        />
      )}
      {(mode === "BANNER" || mode === "FADE") && (
        <div
          className="profile-showcase-hero__banner"
          style={{ background: image ? undefined : heroBackground }}
        >
          {adjustableBanner ? (
            <AdjustedImage
              image={adjustableBanner}
              variant={bannerVariant(mode)}
            />
          ) : (
            image && <img src={image} alt="" />
          )}
          <div className="profile-showcase-hero__fade" />
        </div>
      )}

      <div className="profile-showcase-hero__head">
        <div
          className={cn("profile-showcase-hero__photo", {
            "profile-showcase-hero__photo--grab": canDragPhoto,
          })}
          onPointerDown={handlePhotoDrag}
        >
          <button
            type="button"
            className="profile-showcase-hero__avatar"
            onClick={() => setShowFullscreenAvatar(true)}
            disabled={isEditing || !images.avatar}
          >
            {adjustable.avatar ? (
              <AdjustedImage image={adjustable.avatar} variant="avatar" />
            ) : (
              <Avatar
                size={160}
                alt={userProfile?.displayName}
                src={images.avatar}
              />
            )}
          </button>
          {isEditing && <ProfileMediaButton kind="avatar" />}
        </div>
        {isEditing && (
          <div className="profile-edit__banner-tools">
            {canDragBanner && <ImageAdjustControl kind="banner" />}
            <ProfileMediaButton kind="banner" />
          </div>
        )}

        <div className="profile-showcase-hero__text">
          {isEditing ? (
            <ProfileHeroFields />
          ) : userProfile ? (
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

          {!isEditing && userProfile?.bio && (
            <ProfileBio text={userProfile.bio} />
          )}

          {!isEditing && currentGame && (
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

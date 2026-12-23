import { memo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  AlertIcon,
  ClockIcon,
  CommentIcon,
  EyeClosedIcon,
  HeartFillIcon,
  HeartIcon,
  ImageIcon,
  LockIcon,
  PeopleIcon,
  ShieldIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import { Link } from "@renderer/components";
import {
  getScreenshotGameTitle,
  isScreenshotApproved,
  ProgressiveScreenshotImage,
  SensitiveScreenshotModal,
  useScreenshotSpoiler,
  useSensitiveScreenshotConfirmation,
} from "@renderer/components/screenshots";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useDate, useFormat } from "@renderer/hooks";
import {
  getPrimarySouvenirAchievement,
  shouldShowSouvenirContentWarning,
  useScreenshotImageFallback,
} from "@shared";
import type {
  ProfileScreenshot,
  ProfileSouvenir,
  ProfileVisibility,
  ScreenshotShop,
} from "@types";
import { CaptureGameIcon } from "./capture-game-icon";
import { useCaptureDate } from "./use-capture-date";
import "./capture-card.scss";

interface CaptureGameTagProps {
  title: string;
  iconUrl: string | null;
  link: { shop: ScreenshotShop; objectId: string } | null;
}

function CaptureGameTag({
  title,
  iconUrl,
  link,
}: Readonly<CaptureGameTagProps>) {
  const content = (
    <>
      <CaptureGameIcon title={title} iconUrl={iconUrl} />
      <span className="capture-card__tag-name">{title}</span>
    </>
  );

  if (!link) {
    return (
      <span className="capture-card__tag" title={title}>
        {content}
      </span>
    );
  }

  return (
    <Link
      className="capture-card__tag capture-card__tag--link"
      to={buildGameDetailsPath({ ...link, title })}
      title={title}
    >
      {content}
    </Link>
  );
}

const privacyMarks = {
  PRIVATE: { icon: LockIcon, label: "visibility_private" },
  FRIENDS: { icon: PeopleIcon, label: "visibility_friends" },
} as const;

interface CapturePillsProps {
  visibility: ProfileVisibility | undefined;
  likeCount: number;
  likedByMe: boolean;
  likeLabel: string;
  likeTrack: string;
  isLikeDisabled: boolean;
  commentCount?: number;
  onLike: () => void;
}

function CapturePills({
  visibility,
  likeCount,
  likedByMe,
  likeLabel,
  likeTrack,
  isLikeDisabled,
  commentCount,
  onLike,
}: Readonly<CapturePillsProps>) {
  const { t } = useTranslation("screenshots");
  const { formatNumber } = useFormat();
  const mark =
    visibility === "PRIVATE" || visibility === "FRIENDS"
      ? privacyMarks[visibility]
      : null;

  return (
    <div className="capture-card__pills">
      <div
        className={cn("capture-card__social", {
          "capture-card__social--liked": likedByMe,
        })}
      >
        <button
          type="button"
          className="capture-card__pill capture-card__pill--button"
          data-track={likeTrack}
          title={likeLabel}
          aria-label={`${likeLabel}, ${formatNumber(likeCount)}`}
          aria-pressed={likedByMe}
          aria-disabled={isLikeDisabled}
          onClick={() => {
            if (!isLikeDisabled) onLike();
          }}
        >
          {likedByMe ? <HeartFillIcon size={14} /> : <HeartIcon size={14} />}
          {formatNumber(likeCount)}
        </button>

        {commentCount !== undefined && (
          <span
            className="capture-card__pill"
            role="img"
            title={t("comments_title", { count: commentCount })}
            aria-label={t("comments_title", { count: commentCount })}
          >
            <CommentIcon size={14} />
            {formatNumber(commentCount)}
          </span>
        )}
      </div>

      {mark && (
        <span
          className="capture-card__pill capture-card__pill--icon"
          role="img"
          title={t(mark.label)}
          aria-label={t(mark.label)}
        >
          <mark.icon size={14} />
        </span>
      )}
    </div>
  );
}

interface CaptureMediaProps {
  captureKey: string;
  track: string;
  label: string;
  cover: "spoiler" | "sensitive" | null;
  children: ReactNode;
  onClick: () => void;
}

function CaptureMedia({
  captureKey,
  track,
  label,
  cover,
  children,
  onClick,
}: Readonly<CaptureMediaProps>) {
  const { t } = useTranslation("screenshots");
  const coverLabel = t(
    cover === "sensitive" ? "sensitive_content" : "spoiler_reveal"
  );
  const CoverIcon = cover === "sensitive" ? ShieldIcon : EyeClosedIcon;

  return (
    <button
      type="button"
      className={cn("capture-card__media", {
        "capture-card__media--covered": cover,
      })}
      data-capture={captureKey}
      data-track={track}
      aria-label={cover ? `${coverLabel}. ${label}` : label}
      onClick={onClick}
    >
      {children}
      {cover && (
        <span className="capture-card__cover">
          <CoverIcon size={18} />
          <span>{coverLabel}</span>
        </span>
      )}
    </button>
  );
}

const missingImage = (
  <span className="capture-card__missing">
    <ImageIcon size={28} />
  </span>
);

function ModerationLabel({
  screenshot,
}: Readonly<{ screenshot: ProfileScreenshot }>) {
  const { t } = useTranslation(["user_profile", "screenshots_moderation"]);
  const isBlocked = screenshot.moderationStatus === "BLOCKED";
  const reason = isBlocked
    ? t(screenshot.moderationReason ?? "generic", {
        ns: "screenshots_moderation",
        defaultValue: t("generic", { ns: "screenshots_moderation" }),
      })
    : undefined;

  return (
    <span className="capture-card__pill capture-card__review" title={reason}>
      {isBlocked ? <AlertIcon size={12} /> : <ClockIcon size={12} />}
      {t(isBlocked ? "shots_not_approved" : "shots_under_review")}
    </span>
  );
}

interface ScreenshotCaptureCardProps {
  screenshot: ProfileScreenshot;
  isOwner: boolean;
  isLiking: boolean;
  showCommentCount: boolean;
  onOpen: (screenshot: ProfileScreenshot) => void;
  onLike: (screenshot: ProfileScreenshot) => void;
  onImageError: (screenshot: ProfileScreenshot) => Promise<void>;
}

export const ScreenshotCaptureCard = memo(function ScreenshotCaptureCard({
  screenshot,
  isOwner,
  isLiking,
  showCommentCount,
  onOpen,
  onLike,
  onImageError,
}: Readonly<ScreenshotCaptureCardProps>) {
  const { t } = useTranslation("screenshots");
  const { formatDateTime } = useDate();
  const formatCaptureDate = useCaptureDate();
  const spoiler = useScreenshotSpoiler(screenshot);
  const sensitive = useSensitiveScreenshotConfirmation(screenshot);
  const imageUrl = screenshot.thumbnailUrl ?? screenshot.imageUrl;
  const { hasImage, handleImageError } = useScreenshotImageFallback(
    imageUrl,
    () => onImageError(screenshot)
  );
  const isApproved = isScreenshotApproved(screenshot);
  const title = getScreenshotGameTitle(screenshot, t);
  const date = formatCaptureDate(screenshot.capturedAt);
  let cover: CaptureMediaProps["cover"] = null;
  if (sensitive.isHidden) cover = "sensitive";
  else if (spoiler.isHidden) cover = "spoiler";

  const handleClick = () => {
    if (sensitive.isHidden) {
      sensitive.requestReveal(() => onOpen(screenshot));
    } else if (spoiler.isHidden) {
      spoiler.reveal();
    } else {
      onOpen(screenshot);
    }
  };

  return (
    <li className="capture-card">
      <CaptureMedia
        captureKey={`shots:${screenshot.id}`}
        track="screenshot_open"
        label={t("screenshot_alt", { game: title, date })}
        cover={cover}
        onClick={handleClick}
      >
        {hasImage ? (
          <ProgressiveScreenshotImage
            className="capture-card__image"
            thumbHash={screenshot.thumbHash}
            sources={[imageUrl]}
            alt=""
            loading="lazy"
            onError={() => void handleImageError()}
          />
        ) : (
          missingImage
        )}
      </CaptureMedia>

      <div className="capture-card__top">
        <CaptureGameTag
          title={title}
          iconUrl={screenshot.gameIconUrl}
          link={
            screenshot.isCustomGame || !screenshot.objectId
              ? null
              : { shop: screenshot.shop, objectId: screenshot.objectId }
          }
        />
        <CapturePills
          visibility={isOwner ? screenshot.visibility : undefined}
          likeCount={screenshot.likeCount}
          likedByMe={screenshot.likedByMe}
          likeLabel={t(screenshot.likedByMe ? "unlike" : "like")}
          likeTrack="screenshot_like"
          isLikeDisabled={isLiking || !isApproved}
          commentCount={showCommentCount ? screenshot.commentCount : undefined}
          onLike={() => onLike(screenshot)}
        />
      </div>

      <div className="capture-card__caption capture-card__caption--shot">
        <time
          className="capture-card__date"
          dateTime={new Date(screenshot.capturedAt).toISOString()}
          title={t("captured_on", {
            date: formatDateTime(screenshot.capturedAt),
          })}
        >
          {date}
        </time>
        {isOwner && !isApproved && <ModerationLabel screenshot={screenshot} />}
      </div>

      <SensitiveScreenshotModal {...sensitive.modalProps} />
    </li>
  );
});

interface SouvenirCaptureCardProps {
  souvenir: ProfileSouvenir;
  isOwner: boolean;
  canLike: boolean;
  isLiking: boolean;
  disableNsfwAlert: boolean;
  onOpen: (souvenir: ProfileSouvenir) => void;
  onLike: (souvenir: ProfileSouvenir) => void;
}

export const SouvenirCaptureCard = memo(function SouvenirCaptureCard({
  souvenir,
  isOwner,
  canLike,
  isLiking,
  disableNsfwAlert,
  onOpen,
  onLike,
}: Readonly<SouvenirCaptureCardProps>) {
  const { t } = useTranslation(["user_profile", "screenshots"]);
  const { formatDateTime } = useDate();
  const formatCaptureDate = useCaptureDate();
  const [failedImageUrl, setFailedImageUrl] = useState<string | null>(null);
  const [failedIconUrl, setFailedIconUrl] = useState<string | null>(null);
  const achievement = getPrimarySouvenirAchievement(souvenir);
  const otherCount = souvenir.achievements.length - 1;
  const title = souvenir.gameTitle ?? t("unknown_game", { ns: "screenshots" });
  let rarity: string | null = null;
  if (achievement.isPlatinum) rarity = t("platinum_souvenir");
  else if (achievement.isRare) rarity = t("rare_souvenir");
  let likeLabel = t("sign_in_to_like_souvenir");
  if (canLike) {
    likeLabel = t(souvenir.likedByMe ? "unlike" : "like", {
      ns: "screenshots",
    });
  }

  return (
    <li className="capture-card">
      <CaptureMedia
        captureKey={`souvenirs:${souvenir.id}`}
        track="souvenir_open"
        label={`${achievement.displayName}, ${title}`}
        cover={
          shouldShowSouvenirContentWarning(souvenir, disableNsfwAlert)
            ? "sensitive"
            : null
        }
        onClick={() => onOpen(souvenir)}
      >
        {souvenir.imageUrl && souvenir.imageUrl !== failedImageUrl ? (
          <img
            className="capture-card__image"
            src={souvenir.imageUrl}
            alt=""
            loading="lazy"
            onError={() => setFailedImageUrl(souvenir.imageUrl)}
          />
        ) : (
          missingImage
        )}
      </CaptureMedia>

      <div className="capture-card__top">
        <CaptureGameTag
          title={title}
          iconUrl={souvenir.gameIconUrl}
          link={{ shop: souvenir.shop, objectId: souvenir.objectId }}
        />
        <CapturePills
          visibility={isOwner ? souvenir.visibility : undefined}
          likeCount={souvenir.likeCount}
          likedByMe={souvenir.likedByMe}
          likeLabel={likeLabel}
          likeTrack="souvenir_like"
          isLikeDisabled={isLiking}
          onLike={() => onLike(souvenir)}
        />
      </div>

      <div className="capture-card__caption">
        <span
          className={cn("capture-card__achievement", {
            "capture-card__achievement--rare": achievement.isRare,
          })}
          aria-hidden="true"
        >
          {achievement.achievementIcon &&
          achievement.achievementIcon !== failedIconUrl ? (
            <img
              src={achievement.achievementIcon}
              alt=""
              loading="lazy"
              onError={() => setFailedIconUrl(achievement.achievementIcon)}
            />
          ) : (
            <TrophyIcon size={16} />
          )}
        </span>

        <div className="capture-card__text">
          <span className="capture-card__name">
            <strong>{achievement.displayName}</strong>
            {otherCount > 0 && (
              <span
                className="capture-card__others"
                title={t("souvenir_other_achievements", { count: otherCount })}
              >
                +{otherCount}
              </span>
            )}
          </span>
          <span className="capture-card__meta">
            {rarity && (
              <>
                <em>{rarity}</em>
                {" · "}
              </>
            )}
            <time
              dateTime={new Date(souvenir.capturedAt).toISOString()}
              title={t("souvenir_unlocked_on", {
                date: formatDateTime(achievement.unlockTime),
              })}
            >
              {formatCaptureDate(souvenir.capturedAt)}
            </time>
          </span>
          {achievement.description && (
            <span className="capture-card__description">
              {achievement.description}
            </span>
          )}
        </div>
      </div>
    </li>
  );
});

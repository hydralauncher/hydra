import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import {
  CommentIcon,
  HeartFillIcon,
  HeartIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import cn from "classnames";

import { Avatar } from "../avatar/avatar";
import { Link } from "../link/link";
import { getScreenshotGameTitle } from "../screenshots/screenshot-labels";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useDate, useFormat } from "@renderer/hooks";
import type { Capture } from "@renderer/pages/profile/profile-content/showcase/capture-model";
import { CaptureGameIcon } from "@renderer/pages/profile/profile-content/showcase/capture-game-icon";
import {
  buildProfilePath,
  getPrimarySouvenirAchievement,
  getSouvenirVisualVariant,
} from "@shared";
import type { ProfileScreenshot, ProfileSouvenir } from "@types";

function TimeAgo({ time }: Readonly<{ time: number }>) {
  const { formatDistance, formatDateTime } = useDate();

  return (
    <time dateTime={new Date(time).toISOString()} title={formatDateTime(time)}>
      {formatDistance(time, Date.now(), { addSuffix: true })}
    </time>
  );
}

interface InfoHeadProps {
  icon: ReactNode;
  title: ReactNode;
  line: ReactNode;
  mark?: ReactNode;
  text: string | null;
}

function InfoHead({ icon, title, line, mark, text }: Readonly<InfoHeadProps>) {
  return (
    <>
      <div className="phone-viewer__head">
        <span className="phone-viewer__icon">{icon}</span>
        <div className="phone-viewer__names">
          <h2>{title}</h2>
          <div className="phone-viewer__line">{line}</div>
        </div>
        {mark}
      </div>
      {text?.trim() && <p className="phone-viewer__text">{text}</p>}
    </>
  );
}

interface ShotInfoProps {
  screenshot: ProfileScreenshot;
  showsAuthor: boolean;
  onNavigateAway: () => void;
}

function ShotInfo({
  screenshot,
  showsAuthor,
  onNavigateAway,
}: Readonly<ShotInfoProps>) {
  const { t } = useTranslation("screenshots");
  const { owner, objectId, isCustomGame, shop } = screenshot;
  const title = getScreenshotGameTitle(screenshot, t);

  return (
    <InfoHead
      icon={<CaptureGameIcon title={title} iconUrl={screenshot.gameIconUrl} />}
      title={
        isCustomGame || !objectId ? (
          title
        ) : (
          <Link
            className="phone-viewer__game-link"
            to={buildGameDetailsPath({ shop, objectId, title })}
            onClick={onNavigateAway}
          >
            {title}
          </Link>
        )
      }
      line={
        <>
          {showsAuthor && (
            <>
              <Link
                className="phone-viewer__line-link phone-viewer__line-link--author"
                to={buildProfilePath(owner.id)}
                onClick={onNavigateAway}
              >
                <Avatar size={16} src={owner.profileImageUrl} alt="" />
                <span>{owner.displayName}</span>
              </Link>
              <span aria-hidden="true">·</span>
            </>
          )}
          <span>
            {t("screenshot")} · <TimeAgo time={screenshot.capturedAt} />
          </span>
        </>
      }
      mark={
        isCustomGame && (
          <span className="screenshot-lightbox__tag">
            {t("custom_game_tag")}
          </span>
        )
      }
      text={screenshot.description}
    />
  );
}

interface SouvenirInfoProps {
  souvenir: ProfileSouvenir;
  onNavigateAway: () => void;
}

function SouvenirInfo({
  souvenir,
  onNavigateAway,
}: Readonly<SouvenirInfoProps>) {
  const { t } = useTranslation("user_profile");
  const [failedIconUrl, setFailedIconUrl] = useState<string | null>(null);
  const achievement = getPrimarySouvenirAchievement(souvenir);
  const variant = getSouvenirVisualVariant(achievement);
  const title = souvenir.gameTitle ?? t("unknown_game");
  const iconUrl = achievement.achievementIcon;
  const { shop, objectId } = souvenir;

  return (
    <InfoHead
      icon={
        iconUrl && iconUrl !== failedIconUrl ? (
          <img
            src={iconUrl}
            alt=""
            draggable={false}
            onError={() => setFailedIconUrl(iconUrl)}
          />
        ) : (
          <TrophyIcon size={20} />
        )
      }
      title={achievement.displayName}
      line={
        <Link
          className="phone-viewer__line-link"
          to={buildGameDetailsPath({ shop, objectId, title })}
          onClick={onNavigateAway}
        >
          <CaptureGameIcon title={title} iconUrl={souvenir.gameIconUrl} />
          <span>
            {title} · <TimeAgo time={achievement.unlockTime} />
          </span>
        </Link>
      }
      mark={
        variant && (
          <span
            className={`phone-viewer__rarity profile-souvenir-lightbox__rarity profile-souvenir-lightbox__rarity--${variant}`}
          >
            {t(`${variant}_souvenir`)}
          </span>
        )
      }
      text={achievement.description}
    />
  );
}

export interface ViewerLike {
  count: number;
  isLiked: boolean;
  isDisabled: boolean;
  label: string;
  track: string;
  onLike: () => void;
}

interface ViewerInfoProps {
  capture: Capture;
  showsAuthor: boolean;
  like: ViewerLike;
  commentCount: number | null;
  isCommentsOpen: boolean;
  onComments: () => void;
  onNavigateAway: () => void;
}

export function ViewerInfo({
  capture,
  showsAuthor,
  like,
  commentCount,
  isCommentsOpen,
  onComments,
  onNavigateAway,
}: Readonly<ViewerInfoProps>) {
  const { t } = useTranslation("screenshots");
  const { formatNumber } = useFormat();

  return (
    <section className="phone-viewer__info">
      {capture.source === "shots" ? (
        <ShotInfo
          key={capture.key}
          screenshot={capture.item}
          showsAuthor={showsAuthor}
          onNavigateAway={onNavigateAway}
        />
      ) : (
        <SouvenirInfo
          key={capture.key}
          souvenir={capture.item}
          onNavigateAway={onNavigateAway}
        />
      )}
      <div className="phone-viewer__actions">
        <button
          type="button"
          className={cn("phone-viewer__action", {
            "phone-viewer__action--liked": like.isLiked,
          })}
          data-track={like.track}
          aria-label={`${like.label}, ${formatNumber(like.count)}`}
          aria-pressed={like.isLiked}
          aria-disabled={like.isDisabled}
          onClick={() => {
            if (!like.isDisabled) like.onLike();
          }}
        >
          {like.isLiked ? <HeartFillIcon size={16} /> : <HeartIcon size={16} />}
          <span>{formatNumber(like.count)}</span>
        </button>
        {commentCount !== null && (
          <button
            type="button"
            className="phone-viewer__action"
            aria-label={t("comments_title", { count: commentCount })}
            aria-haspopup="dialog"
            aria-expanded={isCommentsOpen}
            onClick={onComments}
          >
            <CommentIcon size={16} />
            <span>{formatNumber(commentCount)}</span>
          </button>
        )}
      </div>
    </section>
  );
}

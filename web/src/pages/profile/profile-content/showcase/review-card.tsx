import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import cn from "classnames";
import { StarFillIcon, StarIcon, ThumbsupIcon } from "@primer/octicons-react";
import { Languages } from "lucide-react";
import { LucideTrashIcon } from "@renderer/components/lucide-trash-icon/lucide-trash-icon";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useFormat } from "@renderer/hooks";
import {
  getLanguageDisplayName,
  getReviewTranslation,
  sanitizeHtml,
} from "@shared";
import { getRatingText } from "../rating-text";
import type { UserReview } from "../use-profile-reviews";
import { LONG_REVIEW_LENGTH, reviewPlainText } from "./reviews-model";
import type { ReviewArtSource } from "./use-review-art";
import { useIsTextCut } from "./use-is-text-cut";
import { usePlaytimeLabel } from "./use-playtime-label";
import "./review-card.scss";

const STARS = [1, 2, 3, 4, 5];

interface ReviewArtProps {
  title: string;
  sources: ReviewArtSource[] | null;
}

function ReviewArt({ title, sources }: Readonly<ReviewArtProps>) {
  const [failedUrls, setFailedUrls] = useState<readonly string[]>([]);
  const source = sources?.find(({ url }) => !failedUrls.includes(url));

  return (
    <span className="review-card__art" aria-hidden="true">
      {source && (
        <img
          key={source.url}
          src={source.url}
          alt=""
          className={cn({ "review-card__icon": source.isIcon })}
          onError={() => setFailedUrls((current) => [...current, source.url])}
        />
      )}
      {sources && !source && <b>{Array.from(title.trim())[0] ?? "?"}</b>}
    </span>
  );
}

interface ReviewVoteProps {
  isUpvote: boolean;
  isActive: boolean;
  isVoting: boolean;
  count: number;
  onVote: () => void;
}

function ReviewVote({
  isUpvote,
  isActive,
  isVoting,
  count,
  onVote,
}: Readonly<ReviewVoteProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const label = t(isUpvote ? "review_helpful" : "review_not_helpful");

  return (
    <button
      type="button"
      data-track={isUpvote ? "review_upvote" : "review_downvote"}
      className={cn("review-card__action", {
        "review-card__action--active": isActive,
        "review-card__action--down": !isUpvote,
      })}
      title={label}
      aria-label={`${label}: ${formatNumber(count)}`}
      aria-pressed={isActive}
      aria-disabled={isVoting}
      onClick={isVoting ? undefined : onVote}
    >
      <ThumbsupIcon size={13} />
      <span>{formatNumber(count)}</span>
    </button>
  );
}

interface ReviewCardProps {
  review: UserReview;
  isOwnReview: boolean;
  isVoting: boolean;
  art: ReviewArtSource[] | null;
  onSeen: (game: UserReview["game"]) => void;
  onVote: (reviewId: string, isUpvote: boolean) => void;
  onDelete: (reviewId: string) => void;
}

export function ReviewCard({
  review,
  isOwnReview,
  isVoting,
  art,
  onSeen,
  onVote,
  onDelete,
}: Readonly<ReviewCardProps>) {
  const { t, i18n } = useTranslation("user_profile");
  const { t: tGameDetails } = useTranslation("game_details");
  const formatPlaytime = usePlaytimeLabel();
  const cardRef = useRef<HTMLElement>(null);
  const textRef = useRef<HTMLDivElement>(null);
  const moreRef = useRef<HTMLButtonElement>(null);
  const [isExpanded, setIsExpanded] = useState(false);
  const [isOriginalShown, setIsOriginalShown] = useState(false);
  const { game } = review;

  useEffect(() => {
    const card = cardRef.current;
    if (!card) return undefined;

    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      observer.disconnect();
      onSeen(game);
    });
    observer.observe(card);
    return () => observer.disconnect();
  }, [game, onSeen]);

  const translation = getReviewTranslation({
    translations: review.translations,
    detectedLanguage: review.detectedLanguage,
    language: i18n.language,
    isOwnReview,
  });
  const content = translation ?? review.reviewHtml;
  const isLong = reviewPlainText(content).length > LONG_REVIEW_LENGTH;
  const { isCut, measure } = useIsTextCut(
    textRef,
    moreRef,
    content,
    isLong && !isExpanded
  );
  const createdAt = new Date(review.createdAt);
  const formatCreatedAt = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(i18n.language, options).format(createdAt);

  return (
    <article ref={cardRef} className="review-card">
      <header className="review-card__header">
        <ReviewArt title={game.title} sources={art} />
        <div className="review-card__heading">
          <Link
            to={buildGameDetailsPath(game)}
            className="review-card__game"
            title={game.title}
          >
            {game.title}
          </Link>
          <div className="review-card__meta">
            <span
              className="review-card__stars"
              role="img"
              title={getRatingText(review.score, tGameDetails)}
              aria-label={t("widget_rev_stars", { count: review.score })}
            >
              {STARS.map((star) =>
                star <= review.score ? (
                  <StarFillIcon key={star} size={13} />
                ) : (
                  <StarIcon
                    key={star}
                    size={13}
                    className="review-card__star-off"
                  />
                )
              )}
            </span>
            {Boolean(review.playTimeInSeconds) && (
              <span>
                {t("review_on_record", {
                  amount: formatPlaytime(review.playTimeInSeconds ?? 0),
                })}
              </span>
            )}
          </div>
        </div>
      </header>

      <div
        ref={textRef}
        className={cn("review-card__text", {
          "review-card__text--cut": isLong && !isExpanded,
        })}
        dangerouslySetInnerHTML={{ __html: sanitizeHtml(content) }}
      />
      {isLong && (isExpanded || isCut) && (
        <button
          ref={moreRef}
          type="button"
          data-track="review_expand"
          className="review-card__more"
          aria-expanded={isExpanded}
          onClick={() => setIsExpanded((current) => !current)}
          onBlur={(event) => {
            const isWindowLeft = document.activeElement === event.currentTarget;
            if (!isExpanded && !isWindowLeft) measure();
          }}
        >
          {isExpanded ? tGameDetails("show_less") : t("review_read_more")}
        </button>
      )}

      {translation && (
        <button
          type="button"
          data-track="review_expand"
          className="review-card__translation"
          aria-expanded={isOriginalShown}
          onClick={() => setIsOriginalShown((current) => !current)}
        >
          <Languages size={13} />
          {isOriginalShown
            ? tGameDetails("hide_original")
            : tGameDetails("show_original_translated_from", {
                language: getLanguageDisplayName(
                  review.detectedLanguage,
                  i18n.language
                ),
              })}
        </button>
      )}
      {translation && isOriginalShown && (
        <div
          className="review-card__text review-card__text--original"
          lang={review.detectedLanguage ?? undefined}
          dangerouslySetInnerHTML={{ __html: sanitizeHtml(review.reviewHtml) }}
        />
      )}

      <footer className="review-card__footer">
        <time
          dateTime={review.createdAt}
          title={formatCreatedAt({ dateStyle: "long" })}
        >
          {formatCreatedAt({ month: "short", year: "numeric" })}
        </time>
        <div className="review-card__actions">
          <ReviewVote
            isUpvote
            isActive={review.hasUpvoted}
            isVoting={isVoting}
            count={review.upvotes}
            onVote={() => onVote(review.id, true)}
          />
          <ReviewVote
            isUpvote={false}
            isActive={review.hasDownvoted}
            isVoting={isVoting}
            count={review.downvotes}
            onVote={() => onVote(review.id, false)}
          />
          {isOwnReview && (
            <button
              type="button"
              data-track="review_delete"
              data-review-delete={review.id}
              className="review-card__action"
              title={t("delete_review")}
              aria-label={t("delete_review")}
              onClick={() => onDelete(review.id)}
            >
              <LucideTrashIcon size={14} />
            </button>
          )}
        </div>
      </footer>
    </article>
  );
}

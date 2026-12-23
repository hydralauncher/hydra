import { useContext, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ChevronDownIcon,
  CommentIcon,
  FilterIcon,
  SortDescIcon,
} from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import type { UserReview } from "../use-profile-reviews";
import { CountLabel } from "./count-label";
import { ReviewCard } from "./review-card";
import {
  getReviewOrder,
  matchesReviewStars,
  readStoredReviewSort,
  splitReviewColumns,
  storeReviewSort,
  type ReviewSort,
} from "./reviews-model";
import { TabChips } from "./tab-chips";
import { TabEmpty } from "./tab-empty";
import { TabFailure } from "./tab-failure";
import {
  TabMenu,
  TabMenuHeading,
  TabMenuRadioGroup,
  TabMenuRadioItem,
} from "./tab-menu";
import { TabSkeleton } from "./tab-skeleton";
import type { ReviewStars } from "./tab-state";
import { TabToolbar } from "./tab-toolbar";
import { useDeleteFocus } from "./use-delete-focus";
import { useReviewArt } from "./use-review-art";
import "./reviews-view.scss";

const TWO_COLUMNS_MIN_WIDTH = 720;
const TWO_COLUMNS_MIN_REVIEWS = 3;
const CHIPS_MIN_REVIEWS = 2;
const SKELETON_CARDS = 4;
const SKELETON_CHIPS = 4;

interface ReviewsViewProps {
  reviews: UserReview[];
  isLoading: boolean;
  hasFailed: boolean;
  votingReviews: Set<string>;
  isDeleteOpen: boolean;
  stars: ReviewStars;
  onStarsChange: (stars: ReviewStars) => void;
  onRetry: () => void;
  onVote: (reviewId: string, isUpvote: boolean) => void;
  onDelete: (reviewId: string) => void;
}

function useHeldOrder(
  reviews: UserReview[],
  sort: ReviewSort,
  stars: ReviewStars
) {
  const takeOrder = () => ({
    sort,
    stars,
    ids: getReviewOrder(reviews, sort),
  });
  const [held, setHeld] = useState(takeOrder);
  const isCurrent =
    held.sort === sort &&
    held.stars === stars &&
    reviews.every((review) => held.ids.includes(review.id));
  const order = isCurrent ? held : takeOrder();
  if (!isCurrent) setHeld(order);

  const reviewsById = new Map(reviews.map((review) => [review.id, review]));
  return order.ids.flatMap((id) => reviewsById.get(id) ?? []);
}

interface ReviewListProps extends Pick<
  ReviewsViewProps,
  "votingReviews" | "onVote" | "onDelete"
> {
  reviews: UserReview[];
  shouldFocusFirst: boolean;
  onFirstFocused: () => void;
}

function ReviewList({
  reviews,
  votingReviews,
  shouldFocusFirst,
  onFirstFocused,
  onVote,
  onDelete,
}: Readonly<ReviewListProps>) {
  const { userDetails } = useUserDetails();
  const { getArt, markSeen } = useReviewArt(reviews);
  const listRef = useRef<HTMLDivElement>(null);
  const [isWide, setIsWide] = useState(false);

  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return undefined;

    const measure = () => setIsWide(list.clientWidth >= TWO_COLUMNS_MIN_WIDTH);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(list);
    return () => observer.disconnect();
  }, []);

  useLayoutEffect(() => {
    if (!shouldFocusFirst) return;
    listRef.current?.querySelector("a")?.focus();
    onFirstFocused();
  }, [onFirstFocused, shouldFocusFirst]);

  const columns =
    isWide && reviews.length >= TWO_COLUMNS_MIN_REVIEWS
      ? splitReviewColumns(reviews)
      : [reviews];

  return (
    <div ref={listRef} className="reviews-view">
      {columns.map((column, index) => (
        <div key={index} className="reviews-view__column">
          {column.map((review) => (
            <ReviewCard
              key={review.id}
              review={review}
              isOwnReview={userDetails?.id === review.user.id}
              isVoting={votingReviews.has(review.id)}
              art={getArt(review.game)}
              onSeen={markSeen}
              onVote={onVote}
              onDelete={onDelete}
            />
          ))}
        </div>
      ))}
    </div>
  );
}

export function ReviewsView({
  reviews,
  isLoading,
  hasFailed,
  votingReviews,
  isDeleteOpen,
  stars,
  onStarsChange,
  onRetry,
  onVote,
  onDelete,
}: Readonly<ReviewsViewProps>) {
  const { t } = useTranslation("user_profile");
  const { t: tLibrary } = useTranslation("library");
  const { userProfile, isMe } = useContext(userProfileContext);
  const [sort, setSort] = useState(readStoredReviewSort);
  const [shouldFocusFirst, setShouldFocusFirst] = useState(false);
  const hasChips = reviews.length >= CHIPS_MIN_REVIEWS;
  const activeStars = hasChips ? stars : "all";
  const orderedReviews = useHeldOrder(reviews, sort, activeStars);
  const shownReviews = orderedReviews.filter((review) =>
    matchesReviewStars(review.score, activeStars)
  );
  const trackDelete = useDeleteFocus(reviews, shownReviews, isDeleteOpen);

  const hasReviews = reviews.length > 0;
  const isFirstLoad = isLoading && !hasReviews;

  if (hasFailed && !hasReviews && !isLoading) {
    return <TabFailure title={t("reviews_load_failed")} onRetry={onRetry} />;
  }

  if (!hasReviews && !isFirstLoad) {
    return (
      <TabEmpty
        icon={CommentIcon}
        title={t("no_reviews")}
        text={
          isMe
            ? t("reviews_empty_text")
            : t("reviews_empty_visitor_text", {
                name: userProfile?.displayName,
              })
        }
      />
    );
  }

  const sorts: { value: ReviewSort; label: string }[] = [
    { value: "helpful", label: t("reviews_sort_helpful") },
    { value: "newest", label: t("shots_sort_newest") },
    { value: "highest", label: t("reviews_sort_highest") },
  ];

  const handleSortChange = (value: string) => {
    const nextSort = value as ReviewSort;
    setSort(nextSort);
    storeReviewSort(nextSort);
  };

  const countOf = (value: ReviewStars) =>
    reviews.filter((review) => matchesReviewStars(review.score, value)).length;

  const chips = [
    { key: "all" as const, label: t("shots_all") },
    { key: "5" as const, label: t("reviews_stars", { count: 5 }) },
    { key: "4" as const, label: t("reviews_stars", { count: 4 }) },
    { key: "low" as const, label: t("reviews_three_or_less") },
  ]
    .map((chip) => ({
      ...chip,
      count: countOf(chip.key),
      isSelected: chip.key === activeStars,
      onSelect: () => onStarsChange(chip.key),
    }))
    .filter((chip) => chip.count > 0 || chip.isSelected);

  return (
    <>
      <TabToolbar>
        {!isFirstLoad && (
          <CountLabel
            kind="reviews"
            shown={shownReviews.length}
            total={reviews.length}
          />
        )}
        <TabMenu
          label={tLibrary("sort_by")}
          track="profile_sort"
          isDisabled={isFirstLoad}
          trigger={
            <>
              <SortDescIcon size={16} />
              <span>{sorts.find(({ value }) => value === sort)?.label}</span>
              <ChevronDownIcon size={12} />
            </>
          }
        >
          <TabMenuHeading>{tLibrary("sort_by")}</TabMenuHeading>
          <TabMenuRadioGroup value={sort} onValueChange={handleSortChange}>
            {sorts.map(({ value, label }) => (
              <TabMenuRadioItem
                key={value}
                value={value}
                label={label}
                mark="check"
              />
            ))}
          </TabMenuRadioGroup>
        </TabMenu>
      </TabToolbar>

      {hasChips && (
        <div data-track="profile_reviews_stars">
          <TabChips label={t("filters_show")} chips={chips} />
        </div>
      )}

      {isFirstLoad && (
        <>
          <div aria-hidden="true">
            <TabSkeleton
              count={SKELETON_CHIPS}
              className="reviews-view__skeleton-chips"
              shapeClassName="reviews-view__skeleton-chip"
            />
          </div>
          <TabSkeleton
            count={SKELETON_CARDS}
            className="reviews-view__skeleton"
            shapeClassName="reviews-view__skeleton-card"
          />
        </>
      )}

      {!isFirstLoad && shownReviews.length === 0 && (
        <TabEmpty
          icon={FilterIcon}
          title={t("widget_empty_filter_title")}
          text={t("filter_try_another")}
        >
          <Button
            theme="outline"
            data-track="profile_tab_clear"
            onClick={() => {
              onStarsChange("all");
              setShouldFocusFirst(true);
            }}
          >
            {t("widget_empty_filter_all")}
          </Button>
        </TabEmpty>
      )}

      {shownReviews.length > 0 && (
        <ReviewList
          reviews={shownReviews}
          votingReviews={votingReviews}
          shouldFocusFirst={shouldFocusFirst}
          onFirstFocused={() => setShouldFocusFirst(false)}
          onVote={onVote}
          onDelete={(reviewId) => {
            trackDelete(reviewId);
            onDelete(reviewId);
          }}
        />
      )}
    </>
  );
}

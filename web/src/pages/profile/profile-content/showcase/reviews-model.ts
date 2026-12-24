import { logger } from "@renderer/logger";
import { PROFILE_REVIEWS_SORT_STORAGE_KEY } from "@renderer/session-state-keys";
import { sanitizeHtml, stripHtml } from "@shared";
import type { UserReview } from "../use-profile-reviews";
import type { ReviewStars } from "./tab-state";

export type ReviewSort = "helpful" | "newest" | "highest";

export const LONG_REVIEW_LENGTH = 420;

const CARD_BASE_HEIGHT = 140;
const HEIGHT_PER_CHARACTER = 0.35;

const REVIEW_SORTS: readonly string[] = ["helpful", "newest", "highest"];

const isReviewSort = (value: string | null): value is ReviewSort =>
  value !== null && REVIEW_SORTS.includes(value);

export const readStoredReviewSort = (): ReviewSort => {
  try {
    const saved = localStorage.getItem(PROFILE_REVIEWS_SORT_STORAGE_KEY);
    return isReviewSort(saved) ? saved : "helpful";
  } catch {
    return "helpful";
  }
};

export const storeReviewSort = (sort: ReviewSort) => {
  try {
    localStorage.setItem(PROFILE_REVIEWS_SORT_STORAGE_KEY, sort);
  } catch (error) {
    logger.error("Failed to store the review sort", error);
  }
};

const byNewest = (a: UserReview, b: UserReview) =>
  new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime();

const byUpvotes = (a: UserReview, b: UserReview) => b.upvotes - a.upvotes;

const COMPARATORS: Record<
  ReviewSort,
  (a: UserReview, b: UserReview) => number
> = {
  helpful: (a, b) => byUpvotes(a, b) || byNewest(a, b),
  newest: byNewest,
  highest: (a, b) => b.score - a.score || byUpvotes(a, b) || byNewest(a, b),
};

export const getReviewOrder = (
  reviews: readonly UserReview[],
  sort: ReviewSort
) => [...reviews].sort(COMPARATORS[sort]).map((review) => review.id);

export const matchesReviewStars = (score: number, stars: ReviewStars) => {
  if (stars === "all") return true;
  return stars === "low" ? score <= 3 : score === Number(stars);
};

export const reviewPlainText = (html: string) => stripHtml(sanitizeHtml(html));

export const splitReviewColumns = (reviews: readonly UserReview[]) => {
  const columns = [
    { reviews: [] as UserReview[], height: 0 },
    { reviews: [] as UserReview[], height: 0 },
  ];

  for (const review of reviews) {
    const [left, right] = columns;
    const column = left.height <= right.height ? left : right;
    const { length } = reviewPlainText(review.reviewHtml);
    column.reviews.push(review);
    column.height +=
      CARD_BASE_HEIGHT +
      Math.min(length, LONG_REVIEW_LENGTH) * HEIGHT_PER_CHARACTER;
  }

  return columns.map((column) => column.reviews);
};

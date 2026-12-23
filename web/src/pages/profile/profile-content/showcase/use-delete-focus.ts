import { useEffect, useLayoutEffect, useRef } from "react";
import { focusIfLost } from "../../focus-if-lost";
import type { UserReview } from "../use-profile-reviews";

const findDeleteButton = (reviewId: string) =>
  document.querySelector<HTMLElement>(
    `[data-review-delete="${CSS.escape(reviewId)}"]`
  );

const findFallback = () =>
  document.querySelector<HTMLElement>(
    '[data-track="profile_reviews_stars"] [aria-pressed="true"]'
  ) ??
  document.querySelector<HTMLElement>(".showcase-tabs__nav [aria-current]");

export function useDeleteFocus(
  reviews: UserReview[],
  shownReviews: UserReview[],
  isDeleteOpen: boolean
) {
  const candidatesRef = useRef<string[]>([]);
  const reviewIds = reviews.map((review) => review.id).join();

  const restoreFocus = () => {
    const [firstButton] = candidatesRef.current.flatMap(
      (id) => findDeleteButton(id) ?? []
    );
    focusIfLost(firstButton ?? findFallback());
  };

  useEffect(() => {
    if (isDeleteOpen || candidatesRef.current.length === 0) return;
    restoreFocus();
  }, [isDeleteOpen]);

  useLayoutEffect(() => {
    if (isDeleteOpen || candidatesRef.current.length === 0) return;
    restoreFocus();
    candidatesRef.current = [];
  }, [reviewIds]);

  return (reviewId: string) => {
    const ids = shownReviews.map((review) => review.id);
    const index = ids.indexOf(reviewId);
    candidatesRef.current = [
      ...ids.slice(index),
      ...ids.slice(0, index).reverse(),
    ];
  };
}

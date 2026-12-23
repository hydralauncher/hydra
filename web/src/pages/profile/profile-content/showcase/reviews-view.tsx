import { useUserDetails } from "@renderer/hooks";
import { ReviewsTab } from "../reviews-tab";
import { getRatingText } from "../rating-text";
import type { UserReview } from "../use-profile-reviews";
import type { ReviewStars } from "./tab-state";
import { usePlaytimeLabel } from "./use-playtime-label";

export interface ReviewsViewProps {
  reviews: UserReview[];
  isLoading: boolean;
  hasFailed: boolean;
  votingReviews: Set<string>;
  stars: ReviewStars;
  onStarsChange: (stars: ReviewStars) => void;
  onRetry: () => void;
  onVote: (reviewId: string, isUpvote: boolean) => void;
  onDelete: (reviewId: string) => void;
}

export function ReviewsView({
  reviews,
  isLoading,
  votingReviews,
  onVote,
  onDelete,
}: Readonly<ReviewsViewProps>) {
  const { userDetails } = useUserDetails();
  const formatPlaytime = usePlaytimeLabel();

  return (
    <ReviewsTab
      reviews={reviews}
      isLoadingReviews={isLoading}
      votingReviews={votingReviews}
      userDetailsId={userDetails?.id}
      formatPlayTime={formatPlaytime}
      getRatingText={getRatingText}
      onVote={onVote}
      onDelete={onDelete}
    />
  );
}

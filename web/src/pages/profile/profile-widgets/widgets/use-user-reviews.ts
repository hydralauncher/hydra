import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { GameShop } from "@types";

export interface ProfileReview {
  id: string;
  reviewHtml: string;
  score: number;
  playTimeInSeconds?: number;
  upvotes: number;
  downvotes: number;
  createdAt: string;
  game: {
    title: string;
    iconUrl: string;
    objectId: string;
    shop: GameShop;
  };
}

interface ReviewsPage {
  reviews: ProfileReview[];
}

export const reviewText = (html: string) =>
  new DOMParser().parseFromString(html, "text/html").body.textContent?.trim() ??
  "";

export function useUserReviews(): ProfileReview[] | null {
  const { userProfile } = useContext(userProfileContext);
  const userId = userProfile?.id;
  const [reviews, setReviews] = useState<ProfileReview[] | null>(null);

  useEffect(() => {
    if (!userId) return undefined;
    let isActive = true;
    bridge.hydraApi
      .get<ReviewsPage>(`/users/${userId}/reviews`, { needsAuth: false })
      .then((page) => {
        if (isActive) setReviews(page.reviews ?? []);
      })
      .catch((error) => {
        logger.error("Failed to fetch reviews", error);
        if (isActive) setReviews([]);
      });
    return () => {
      isActive = false;
    };
  }, [userId]);

  return reviews;
}

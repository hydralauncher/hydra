import { useContext, useEffect, useMemo, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { GameShop } from "@types";
import type { WidgetSettings } from "../layout/layout-document";
import { useWidgetSeed } from "./overview-seed";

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

export function useUserReviews(
  widgetId?: string,
  settings?: WidgetSettings
): ProfileReview[] | null {
  const { userProfile } = useContext(userProfileContext);
  const userId = userProfile?.id;
  const seed = useWidgetSeed(widgetId, settings, "rev");
  const [reviews, setReviews] = useState<ProfileReview[] | null>(null);
  const seeded = useMemo(
    () =>
      seed
        ? [seed.review as ProfileReview | null | undefined].filter(
            (review): review is ProfileReview => Boolean(review)
          )
        : null,
    [seed]
  );

  useEffect(() => {
    if (!userId || seeded) return undefined;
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
  }, [userId, seeded]);

  return seeded ?? reviews;
}

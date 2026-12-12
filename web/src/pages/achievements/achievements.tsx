import { setHeaderTitle } from "@renderer/features";
import { useAppDispatch, useUserDetails } from "@renderer/hooks";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";
import { useTranslation } from "react-i18next";
import type { ComparedAchievements, GameShop } from "@types";
import { useEffect, useMemo, useState } from "react";
import { useParams, useSearchParams } from "react-router";
import { getGameTitleHint } from "@shared";
import {
  GameDetailsContextConsumer,
  GameDetailsContextProvider,
} from "@renderer/context";
import { SkeletonTheme } from "react-loading-skeleton";
import { AchievementsSkeleton } from "./achievements-skeleton";
import { AchievementsContent } from "./achievements-content";
import { CanonicalGamePath } from "../game-details/canonical-game-path";

import { bridge } from "@renderer/platform";

/** Tab title: "<game> · Achievements · Hydra". */
function AchievementsDocumentTitle({
  gameTitle,
}: Readonly<{ gameTitle: string | null }>) {
  const { t } = useTranslation("game_details");
  useDocumentTitle(gameTitle ? `${gameTitle} · ${t("achievements")}` : null);
  return null;
}

export default function Achievements() {
  // Path: /game/:shop/:objectId/:slug?/achievements, with `?user=` to
  // compare against another user.
  const { objectId, shop } = useParams();
  const [searchParams] = useSearchParams();
  const title = getGameTitleHint(shop!, objectId!);
  const userId = searchParams.get("user");

  const { userDetails } = useUserDetails();

  const [comparedAchievements, setComparedAchievements] =
    useState<ComparedAchievements | null>(null);
  const [isComparing, setIsComparing] = useState(false);

  const dispatch = useAppDispatch();

  useEffect(() => {
    if (title) {
      dispatch(setHeaderTitle(title));
    }
  }, [dispatch, title]);

  useEffect(() => {
    setComparedAchievements(null);
    setIsComparing(false);

    if (userDetails?.id == userId) {
      return;
    }

    if (objectId && shop && userId) {
      bridge
        .getComparedUnlockedAchievements(objectId, shop as GameShop, userId)
        .then(setComparedAchievements);
    }
  }, [objectId, shop, userDetails?.id, userId]);

  const otherUserId = userDetails?.id === userId ? null : userId;

  const otherUser = useMemo(() => {
    if (!otherUserId || !comparedAchievements) return null;

    return {
      id: otherUserId,
      displayName: comparedAchievements.target.displayName,
      profileImageUrl: comparedAchievements.target.profileImageUrl,
      totalAchievementCount: comparedAchievements.target.totalAchievementCount,
      unlockedAchievementCount:
        comparedAchievements.target.unlockedAchievementCount,
    };
  }, [otherUserId, comparedAchievements]);

  return (
    <GameDetailsContextProvider
      gameTitle={title}
      shop={shop as GameShop}
      objectId={objectId!}
      lockAchievementIdentity
    >
      <GameDetailsContextConsumer>
        {({ isLoading, achievements, shopDetails, gameTitle }) => {
          const showSkeleton =
            isLoading ||
            achievements === null ||
            (otherUserId && comparedAchievements === null);

          return (
            <SkeletonTheme baseColor="#1c1c1c" highlightColor="#444">
              <AchievementsDocumentTitle
                gameTitle={
                  (isLoading ? title : (shopDetails?.name ?? gameTitle)) || null
                }
              />
              <CanonicalGamePath
                title={isLoading ? "" : (shopDetails?.name ?? gameTitle)}
                suffix="/achievements"
              />

              {showSkeleton ? (
                <AchievementsSkeleton />
              ) : (
                <AchievementsContent
                  otherUser={otherUser}
                  comparedAchievements={comparedAchievements!}
                  isComparing={isComparing}
                  onComparingChange={setIsComparing}
                />
              )}
            </SkeletonTheme>
          );
        }}
      </GameDetailsContextConsumer>
    </GameDetailsContextProvider>
  );
}

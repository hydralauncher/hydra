import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { requestUserProfile } from "@renderer/context/user-profile/profile-prefetch";
import {
  appendProfileLibraryFilterParams,
  ensureArray,
  getProfileLibraryFilter,
} from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { Badge, UserProfile, UserStats } from "@types";

const requestStats = (userId: string) => {
  const params = new URLSearchParams();
  appendProfileLibraryFilterParams(params, getProfileLibraryFilter("all"));
  return bridge.hydraApi.get<UserStats>(
    `/users/${userId}/stats?${params.toString()}`,
    { needsAuth: false }
  );
};

const requestBadges = async (locale: string) => {
  const badges = await bridge.hydraApi.get<Badge[]>(
    `/badges?${new URLSearchParams({ locale }).toString()}`,
    { needsAuth: false }
  );
  return ensureArray<Badge>(badges, "/badges");
};

export function useShopProfile(userId: string) {
  const { i18n } = useTranslation();
  const locale = i18n.language.split("-")[0];
  const outerContext = useContext(userProfileContext);
  const [userProfile, setUserProfile] = useState<UserProfile | null>(null);
  const [userStats, setUserStats] = useState<UserStats | null>(null);
  const [isLoadingUserStats, setIsLoadingUserStats] = useState(true);
  const [badges, setBadges] = useState<Badge[]>([]);

  useEffect(() => {
    let isCancelled = false;
    requestUserProfile(userId)
      .then((profile) => {
        if (!isCancelled) setUserProfile(profile);
      })
      .catch((error) => logger.error("Failed to load the own profile", error));
    requestStats(userId)
      .then((stats) => {
        if (!isCancelled) setUserStats(stats);
      })
      .catch((error) => logger.error("Failed to load the own stats", error))
      .finally(() => {
        if (!isCancelled) setIsLoadingUserStats(false);
      });
    return () => {
      isCancelled = true;
    };
  }, [userId]);

  useEffect(() => {
    let isCancelled = false;
    requestBadges(locale)
      .then((loaded) => {
        if (!isCancelled) setBadges(loaded);
      })
      .catch((error) => logger.error("Failed to load the badges", error));
    return () => {
      isCancelled = true;
    };
  }, [locale]);

  return useMemo(
    () => ({
      ...outerContext,
      userProfile,
      userStats,
      isLoadingUserStats,
      badges,
      isMe: true,
    }),
    [badges, isLoadingUserStats, outerContext, userProfile, userStats]
  );
}

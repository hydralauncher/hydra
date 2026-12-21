import { useEffect, useState, useCallback } from "react";

import { logger } from "@renderer/logger";
import { ensureArray } from "@renderer/helpers";

import { bridge } from "@renderer/platform";
export enum Feature {
  CheckDownloadWritePermission = "CHECK_DOWNLOAD_WRITE_PERMISSION",
  TorBox = "TORBOX",
  Premiumize = "PREMIUMIZE",
  AllDebrid = "ALLDEBRID",
  Nimbus = "NIMBUS",
  NimbusPreview = "NIMBUS_PREVIEW",
  ChatImages = "CHAT_IMAGES",
  Gamification = "GAMIFICATION",
  GamificationShop = "GAMIFICATION_SHOP",
  Screenshots = "SCREENSHOTS",
  ScreenshotComments = "SCREENSHOT_COMMENTS",
  GameLeaderboardsExtended = "GAME_LEADERBOARDS_EXTENDED",
  GlobalLeaderboards = "GLOBAL_LEADERBOARDS",
  LeaderboardReports = "LEADERBOARD_REPORTS",
  MultipartHosterDownloads = "MULTIPART_HOSTER_DOWNLOADS",
  LeaderboardBadges = "LEADERBOARD_BADGES",
  Recompilations = "RECOMPILATIONS",
  RecompilationCloudSaves = "RECOMPILATION_CLOUD_SAVES",
  ProfileLayout = "PROFILE_LAYOUT",
}

const DEV_FORCED_FEATURES_KEY = "dev-forced-features";

export const readDevForcedFeatures = (): string[] => {
  if (!import.meta.env.DEV) return [];
  return (localStorage.getItem(DEV_FORCED_FEATURES_KEY) ?? "")
    .split(",")
    .map((feature) => feature.trim())
    .filter(Boolean);
};

export const readCachedFeatures = (): string[] => {
  try {
    const parsed = JSON.parse(localStorage.getItem("features") ?? "[]");
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
};

export const isFeatureCached = (feature: Feature) =>
  readCachedFeatures().includes(feature) ||
  readDevForcedFeatures().includes(feature);

const FEATURES_TTL_MS = 30_000;

let pendingFeatures: Promise<string[]> | null = null;
let featuresOwner: string | null | undefined;

export const loadFeatures = (ownerId?: string | null): Promise<string[]> => {
  if (
    ownerId !== undefined &&
    featuresOwner !== undefined &&
    featuresOwner !== ownerId
  ) {
    pendingFeatures = null;
  }
  if (ownerId !== undefined) featuresOwner = ownerId;
  if (!pendingFeatures) {
    const request = bridge.hydraApi
      .get<string[]>("/features", { needsAuth: false })
      .then((response) => {
        const features = ensureArray<string>(response, "/features");
        localStorage.setItem("features", JSON.stringify(features));
        return features;
      });
    pendingFeatures = request;
    const expire = () => {
      if (pendingFeatures === request) pendingFeatures = null;
    };
    request.then(() => setTimeout(expire, FEATURES_TTL_MS), expire);
  }
  return pendingFeatures;
};

export function useFeature() {
  const [features, setFeatures] = useState<string[] | null>(null);
  const [hasFeaturesFailed, setHasFeaturesFailed] = useState(false);

  useEffect(() => {
    loadFeatures()
      .then(setFeatures)
      .catch((error) => {
        logger.error(error);
        setHasFeaturesFailed(true);
      });
  }, []);

  const isFeatureEnabled = useCallback(
    (feature: Feature) => {
      return (
        (features ?? readCachedFeatures()).includes(feature) ||
        readDevForcedFeatures().includes(feature)
      );
    },
    [features]
  );

  return {
    isFeatureEnabled,
    isFeaturesLoaded: features !== null,
    isFeaturesSettled: features !== null || hasFeaturesFailed,
    Feature,
  };
}

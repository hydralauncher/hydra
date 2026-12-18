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

export function useFeature() {
  const [features, setFeatures] = useState<string[] | null>(null);
  const [hasFeaturesFailed, setHasFeaturesFailed] = useState(false);

  useEffect(() => {
    bridge.hydraApi
      .get<string[]>("/features", { needsAuth: false })
      .then((response) => {
        const safeFeatures = ensureArray<string>(response, "/features");
        localStorage.setItem("features", JSON.stringify(safeFeatures));
        setFeatures(safeFeatures);
      })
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

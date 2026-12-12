import type {
  EmulationCloudSave,
  EmulatorBinary,
  EmulatorSystem,
  EmulationSavePlatform,
  GameShop,
  LibraryGame,
  SouvenirSort,
} from "@types";

import {
  EMULATOR_SYSTEMS,
  platformToRetroArchPlatform,
  platformToSystem,
  RETROARCH_PLATFORM_LABELS,
  getDisplayedPlayTimeInMilliseconds,
  buildGameAchievementsPath,
  buildGamePath,
  buildSettingsPath,
} from "@shared";

import Color from "color";
import i18next from "i18next";
import { v4 as uuidv4 } from "uuid";
import { THEME_WEB_STORE_URL } from "./constants";
import { logger } from "./logger";
import type { SortOption } from "./pages/library/library-display-menu";
import type { SkuRegion } from "./helpers/sku-region";
import {
  appendProfileLibraryFilterParams,
  getProfileLibraryFilter,
  shouldShowSteamLibraryBadge,
  type LibraryCategory,
  type ProfileLibraryFilter,
} from "./pages/library/library-category";

export {
  getDiscRegion,
  getRegionsFromSkus,
  getSkuRegion,
  getSkuRegionFromSaveIdentity,
  type SkuRegion,
} from "./helpers/sku-region";

// Pixel-art flag icons from R74n PixelFlags (https://r74n.com/pixelflags).
import flagUS from "./assets/flags/us.png";
import flagEU from "./assets/flags/eu.png";
import flagJP from "./assets/flags/jp.png";
import flagKR from "./assets/flags/kr.png";
import flagAsia from "./assets/flags/asia.png";

export const ensureArray = <T>(value: unknown, source: string): T[] => {
  if (Array.isArray(value)) return value as T[];

  let preview: string | undefined;
  try {
    preview =
      typeof value === "string"
        ? value.slice(0, 200)
        : JSON.stringify(value)?.slice(0, 200);
  } catch {
    preview = `<unserializable ${typeof value}>`;
  }

  logger.warn(
    `Expected an array from ${source}, received (${typeof value}): ${preview}`
  );
  return [];
};

export const platformToEmulationSavePlatform = (
  platform?: string | null
): EmulationSavePlatform | null => {
  if (!platform) return null;
  const normalized = platform.toLowerCase().trim();
  if (/playstation\s*portable|\bpsp\b/.test(normalized)) return "psp";
  if (/playstation\s*[34]|\bps[34]\b/.test(normalized)) return null;
  if (/playstation\s*2|\bps2\b/.test(normalized)) return "ps2";
  if (/playstation(?!\s*(?:[5-9]|vita))|\bps1\b|\bpsx\b/.test(normalized)) {
    return "ps1";
  }
  if (/game\s*cube/.test(normalized)) return "gamecube";
  if (/^(nintendo\s+)?wii$/.test(normalized)) return "wii";
  return null;
};

export const getEmulationSaveMetadataSku = (
  save: Pick<EmulationCloudSave, "metadata">
): string | null => {
  const metadata = save.metadata;
  if (!metadata) return null;
  if ("discId" in metadata && typeof metadata.discId === "string") {
    return metadata.discId;
  }
  if ("gameId" in metadata && typeof metadata.gameId === "string") {
    return metadata.gameId;
  }
  return null;
};

export const SYSTEM_TO_BINARY: Record<EmulatorSystem, EmulatorBinary> = {
  ps1: "duckstation",
  ps2: "pcsx2",
  ps3: "rpcs3",
  ps4: "shadps4",
  psp: "ppsspp",
  dolphin: "dolphin",
};

export {
  platformToRetroArchPlatform,
  platformToSystem,
  RETROARCH_PLATFORM_LABELS,
} from "@shared";

export const RETROARCH_EMULATION_SETTINGS_PATH = buildSettingsPath(
  "emulation",
  { params: { system: "retroarch", section: "emulator" } }
);

export const retroarchLaunchErrorToastKey = (
  code: "RETROARCH_NOT_CONFIGURED" | "CORE_NOT_INSTALLED"
): string =>
  code === "CORE_NOT_INSTALLED"
    ? "core_not_installed_toast"
    : "retroarch_not_configured_toast";

export interface ClassicsBadgeInfo {
  label: string | null;
  icon: string | undefined;
}

export const CLASSICS_PS_PLATFORM_LABELS: Partial<
  Record<EmulatorSystem, string>
> = {
  ps1: "PS",
  ps2: "PS2",
  ps3: "PS3",
  ps4: "PS4",
  psp: "PSP",
  dolphin: "GC/Wii",
};

export const resolveClassicsBadge = (
  shop: GameShop,
  platform: string | null | undefined,
  psLabels: Partial<Record<EmulatorSystem, string>>,
  icons: {
    emulatorIcons: Partial<Record<EmulatorBinary, string>>;
    retroarchIcon: string;
  }
): ClassicsBadgeInfo => {
  if (shop !== "launchbox") return { label: null, icon: undefined };

  const system = platformToSystem(platform);
  if (system) {
    const dolphinLabel = /game\s*cube/i.test(platform ?? "") ? "GC" : "Wii";
    return {
      label: system === "dolphin" ? dolphinLabel : (psLabels[system] ?? null),
      icon: icons.emulatorIcons[SYSTEM_TO_BINARY[system]],
    };
  }

  const retroArchPlatform = platformToRetroArchPlatform(platform);
  if (retroArchPlatform) {
    return {
      label: RETROARCH_PLATFORM_LABELS[retroArchPlatform],
      icon: icons.retroarchIcon,
    };
  }

  return { label: null, icon: undefined };
};

export const formatDownloadProgress = (
  progress?: number,
  fractionDigits?: number
) => {
  if (!progress) return "0%";
  const progressPercentage = progress * 100;

  if (Number(progressPercentage.toFixed(fractionDigits ?? 2)) % 1 === 0)
    return `${Math.floor(progressPercentage)}%`;

  return `${progressPercentage.toFixed(fractionDigits ?? 2)}%`;
};

export const getGameTitleFromExecutablePath = (executablePath: string) =>
  (executablePath.split(/[\\/]/).pop() ?? "").replace(/\.[^/.]+$/, "");

export const buildGameDetailsPath = (
  game: {
    shop: GameShop;
    objectId: string;
    title: string;
    catalogueGame?: { shop: GameShop; objectId: string };
  },
  options?: { reviews?: boolean }
) => {
  const identity = game.catalogueGame ?? game;
  return buildGamePath(
    { shop: identity.shop, objectId: identity.objectId, title: game.title },
    options
  );
};

export const buildGameAchievementPath = (
  game: { shop: GameShop; objectId: string; title: string },
  user?: { userId: string }
) => buildGameAchievementsPath(game, user?.userId);

export const darkenColor = (color: string, amount: number, alpha: number = 1) =>
  new Color(color).darken(amount).alpha(alpha).toString();

export const injectCustomCss = (
  css: string,
  target: HTMLElement = document.head
) => {
  try {
    target.querySelector("#custom-css")?.remove();

    if (css.startsWith(THEME_WEB_STORE_URL)) {
      const link = document.createElement("link");
      link.id = "custom-css";
      link.rel = "stylesheet";
      link.href = css;
      target.appendChild(link);
    } else {
      const style = document.createElement("style");
      style.id = "custom-css";
      style.textContent = `
        ${css}
      `;
      target.appendChild(style);
    }
  } catch (error) {
    logger.error("failed to inject custom css:", error);
  }
};

export const removeCustomCss = (target: HTMLElement = document.head) => {
  target.querySelector("#custom-css")?.remove();
};

export const formatNumber = (num: number): string => {
  const locale = i18next.resolvedLanguage || i18next.language || undefined;

  return new Intl.NumberFormat(locale, {
    notation: "compact",
    compactDisplay: "short",
    maximumFractionDigits: 1,
  }).format(num);
};

/**
 * Generates a UUID v4
 * @returns A random UUID string
 */
export const generateUUID = (): string => {
  return uuidv4();
};

export const getGameKey = (shop: GameShop, objectId: string): string => {
  return `${shop}:${objectId}`;
};

export const isGameCompleted = (
  achievementCount?: number | null,
  unlockedAchievementCount?: number | null
): boolean => {
  if (!achievementCount) return false;
  return (unlockedAchievementCount ?? 0) >= achievementCount;
};

const SKU_REGION_FLAGS: Record<SkuRegion, string> = {
  US: flagUS,
  EU: flagEU,
  JP: flagJP,
  KR: flagKR,
  ASIA: flagAsia,
};

export const getSkuRegionFlag = (region: SkuRegion): string =>
  SKU_REGION_FLAGS[region];

const CLASSICS_LAUNCH_ERROR_CODES = [
  "EMULATOR_NOT_CONFIGURED",
  "BIOS_NOT_CONFIGURED",
  "PLATFORM_UNKNOWN",
  "NO_DISC",
  "EMULATOR_ALREADY_RUNNING",
  "PKG_INSTALLING",
  "PKG_UNREADABLE",
  "RETROARCH_NOT_CONFIGURED",
  "CORE_NOT_INSTALLED",
  "RECOMPILATION_NEEDS_SETUP",
  "RECOMPILATION_ALREADY_RUNNING",
  "RECOMPILATION_LAUNCH_FAILED",
  "RECOMPILATION_NEEDS_UPDATE",
  "PS4_PKG_NEEDS_EXTRACTION",
  "PS4_PKG_JOB_RUNNING",
] as const;

export const getClassicsLaunchErrorCode = (
  error: unknown
): (typeof CLASSICS_LAUNCH_ERROR_CODES)[number] | undefined => {
  const direct = (error as { code?: string })?.code;
  if (direct && CLASSICS_LAUNCH_ERROR_CODES.includes(direct as never)) {
    return direct as (typeof CLASSICS_LAUNCH_ERROR_CODES)[number];
  }

  let message = "";
  if (error instanceof Error) message = error.message;
  else if (typeof error === "string") message = error;
  return CLASSICS_LAUNCH_ERROR_CODES.find((code) => message.includes(code));
};

export const getClassicsLaunchErrorSystem = (
  error: unknown
): EmulatorSystem | undefined => {
  const direct = (error as { system?: string })?.system;
  if (EMULATOR_SYSTEMS.includes(direct as EmulatorSystem))
    return direct as EmulatorSystem;

  let message = "";
  if (error instanceof Error) message = error.message;
  else if (typeof error === "string") message = error;
  return EMULATOR_SYSTEMS.find((system) => message.includes(system));
};

const getPlayTimeDifference = (a: LibraryGame, b: LibraryGame): number => {
  const aHasPlayed = a.lastTimePlayed !== null;
  const bHasPlayed = b.lastTimePlayed !== null;

  if (aHasPlayed && bHasPlayed) {
    const aLastPlayed = new Date(a.lastTimePlayed as Date).getTime();
    const bLastPlayed = new Date(b.lastTimePlayed as Date).getTime();
    return bLastPlayed - aLastPlayed;
  }

  if (aHasPlayed !== bHasPlayed) {
    return aHasPlayed ? -1 : 1;
  }

  return 0;
};

const getMostPlayedDifference = (a: LibraryGame, b: LibraryGame): number =>
  getDisplayedPlayTimeInMilliseconds(b) - getDisplayedPlayTimeInMilliseconds(a);

export const isGameInstalled = (game: LibraryGame): boolean =>
  Boolean(game.executablePath) ||
  game.installedSizeInBytes != null ||
  (game.shop === "launchbox" && (game.discs?.length ?? 0) > 0);

export const isSteamImportedGame = (
  game: Pick<LibraryGame, "shop" | "hasActiveSteamImport"> | null | undefined
): boolean => game?.shop === "steam" && game.hasActiveSteamImport === true;

export const canDownloadOnSteam = (
  game:
    | Pick<LibraryGame, "shop" | "hasActiveSteamImport" | "executablePath">
    | null
    | undefined
): boolean => isSteamImportedGame(game) && !game?.executablePath;

export const isGameReadyToPlay = (game: LibraryGame): boolean =>
  game.shop === "launchbox"
    ? Boolean(game.selectedDiscPath)
    : isGameInstalled(game);

const getAchievementRateDifference = (
  a: LibraryGame,
  b: LibraryGame
): number => {
  const aTotal = a.achievementCount ?? 0;
  const bTotal = b.achievementCount ?? 0;

  if (aTotal === 0 || bTotal === 0) {
    if (aTotal === bTotal) return 0;
    return aTotal === 0 ? 1 : -1;
  }

  const aUnlocked = a.unlockedAchievementCount ?? 0;
  const bUnlocked = b.unlockedAchievementCount ?? 0;

  const rateDifference = bUnlocked * aTotal - aUnlocked * bTotal;
  if (rateDifference !== 0) return rateDifference;

  return bUnlocked - aUnlocked;
};

const libraryTitleCollator = new Intl.Collator(undefined, {
  sensitivity: "base",
});

const compareLibraryGamesByTitle = (
  a: LibraryGame,
  b: LibraryGame,
  ascending = true
): number =>
  ascending
    ? libraryTitleCollator.compare(a.title ?? "", b.title ?? "")
    : libraryTitleCollator.compare(b.title ?? "", a.title ?? "");

export const sortLibraryGames = (
  games: LibraryGame[],
  sortBy: SortOption
): LibraryGame[] => {
  return [...games].sort((a, b) => {
    switch (sortBy) {
      case "recently_played": {
        const difference = getPlayTimeDifference(a, b);
        if (difference !== 0) return difference;
        break;
      }

      case "most_played": {
        const difference = getMostPlayedDifference(a, b);
        if (difference !== 0) return difference;
        break;
      }

      case "achievements": {
        const difference = getAchievementRateDifference(a, b);
        if (difference !== 0) return difference;
        break;
      }

      case "title_desc": {
        return compareLibraryGamesByTitle(a, b, false);
      }

      case "title_asc":
      default:
        break;
    }

    return compareLibraryGamesByTitle(a, b);
  });
};

export const getGameCollectionIds = (game: {
  collectionIds?: string[] | null;
}): string[] => {
  if (Array.isArray(game.collectionIds)) {
    return game.collectionIds;
  }

  const legacyCollectionId = (game as { collectionId?: string | null })
    .collectionId;

  return legacyCollectionId ? [legacyCollectionId] : [];
};

export {
  appendProfileLibraryFilterParams,
  getProfileLibraryFilter,
  shouldShowSteamLibraryBadge,
  type ProfileLibraryFilter,
};

export const resolveImageSource = (
  imageUrl: string | null | undefined
): string => {
  if (!imageUrl) return "";

  const trimmedImageUrl = imageUrl.trim();
  if (!trimmedImageUrl) return "";

  if (
    trimmedImageUrl.startsWith("http://") ||
    trimmedImageUrl.startsWith("https://") ||
    trimmedImageUrl.startsWith("data:") ||
    trimmedImageUrl.startsWith("blob:")
  ) {
    return trimmedImageUrl;
  }

  if (trimmedImageUrl.startsWith("local:")) {
    const normalizedLocalPath = trimmedImageUrl
      .slice("local:".length)
      .replaceAll("\\", "/");
    return `local:${normalizedLocalPath}`;
  }

  const normalizedPath = trimmedImageUrl.replaceAll("\\", "/");
  if (/^[A-Za-z]:\//.test(normalizedPath) || normalizedPath.startsWith("/")) {
    return `local:${normalizedPath}`;
  }

  return normalizedPath;
};

export type ProfileSortOption =
  "playtime" | "achievementCount" | "playedRecently";

export type ProfilePlatformFilter = LibraryCategory;

export const readStoredProfileSort = (): ProfileSortOption => {
  const saved = localStorage.getItem("profile-sort-by");
  return saved === "playtime" ||
    saved === "achievementCount" ||
    saved === "playedRecently"
    ? saved
    : "playedRecently";
};

export const readStoredProfilePlatform = (): ProfilePlatformFilter => {
  const saved = localStorage.getItem("profile-platform");
  return saved === "pc" || saved === "classics" || saved === "all"
    ? saved
    : "all";
};

export type SouvenirGrouping = "game" | "none";

export const readStoredSouvenirSort = (): SouvenirSort => {
  const saved = localStorage.getItem("profile-souvenir-sort-by");
  return saved === "recent" || saved === "oldest" || saved === "rare"
    ? saved
    : "recent";
};

export const readStoredSouvenirGrouping = (): SouvenirGrouping => {
  const saved = localStorage.getItem("profile-souvenir-grouping");
  return saved === "game" || saved === "none" ? saved : "none";
};

export const getShopsForProfilePlatform = (
  platform: ProfilePlatformFilter
): string[] => getProfileLibraryFilter(platform).shops;

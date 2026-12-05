import {
  initializeEpicIntegration,
  startEpicSyncOnStartup,
} from "./services/epic";
import { downloadsSublevel } from "./level/sublevels/downloads";
import { recoverInterruptedInstallers } from "./helpers/recover-interrupted-installers";
import { orderBy } from "lodash-es";
import { Downloader } from "@shared";
import { levelKeys, db } from "./level";
import { refreshGlobalTrackersUrlCache } from "@main/helpers";
import { syncRetroAchievementsEmulatorCredentials } from "@main/services/retro-achievements/emulator-credentials/emulator-credential-sync";
import { reconcileRecompilationDiscs } from "@main/events/recompilation/recompilation-disc";
import { type Download, type UserPreferences } from "../types";
import path from "node:path";
import fs from "node:fs";
import {
  SystemPath,
  CommonRedistManager,
  TorBoxClient,
  RealDebridClient,
  PremiumizeClient,
  AllDebridClient,
  DownloadManager,
  HydraApi,
  uploadGamesBatch,
  startMainLoop,
  Ludusavi,
  Lock,
  DeckyPlugin,
  DownloadSourcesChecker,
  DownloadOrchestrator,
  SSEClient,
  Wine,
  WindowManager,
  ScreenshotInputService,
  logger,
  migrateCloudSaveAutomaticSyncDefaults,
  groupedSouvenirWorker,
} from "@main/services";
import { migrateDownloadSources } from "./helpers/migrate-download-sources";
import { getDirSize } from "./services/download/helpers";
import { isDebridPendingError } from "./services/download/debrid-files";
import { GofileApi } from "./services/hosters";
import { clearLegacyAchievementPersistence } from "./level/clear-legacy-achievements";
import { startSteamSyncOnStartup } from "./services/steam-integration/steam-startup-sync";
import { migrateEmulatorCloudSaveDefaults } from "./services/cloud-save/automatic-sync-emulator-migration";
import { watchSteamLibraries } from "./services/steam-integration/steam-install-watcher";
import { migrateGameVisibilityFields } from "./services/library-sync/game-visibility-migration";
import { UmuUpdater } from "./services/umu-updater";
import { ProtonManager } from "./services/proton-manager";
import { WineTools } from "./services/wine-tools";
import { initializeScreenshots } from "./services/screenshots";
import { setTrackedGamesRunningListenerErrorReporter } from "./services/game-running-state";

/** Lets the window finish loading before Proton/winetricks downloads start. */
const LINUX_COMPAT_TOOLS_STARTUP_DELAY_MS = 2500;

const hasMissingSeedFiles = async (download: Download): Promise<boolean> => {
  if (!download.folderName) return false;

  const downloadTargetPath = path.join(
    download.downloadPath,
    download.folderName
  );

  if (!fs.existsSync(downloadTargetPath)) {
    return true;
  }

  const expectedSize = download.selectedFilesSize ?? download.fileSize ?? 0;

  if (expectedSize <= 0) {
    return false;
  }

  const currentSize = await getDirSize(downloadTargetPath);
  return currentSize < expectedSize;
};

export const loadState = async () => {
  await Lock.acquireLock();
  await clearLegacyAchievementPersistence();
  await migrateCloudSaveAutomaticSyncDefaults();
  await migrateEmulatorCloudSaveDefaults();
  await migrateGameVisibilityFields();

  const userPreferences = await db.get<string, UserPreferences | null>(
    levelKeys.userPreferences,
    {
      valueEncoding: "json",
    }
  );

  Wine.syncUserPreferences(userPreferences);
  setTrackedGamesRunningListenerErrorReporter((error) =>
    logger.error("Tracked games running listener failed", error)
  );
  ScreenshotInputService.syncUserPreferences(userPreferences);

  await import("./events");

  if (userPreferences?.realDebridApiToken) {
    RealDebridClient.authorize(userPreferences.realDebridApiToken);
  }

  if (userPreferences?.premiumizeApiToken) {
    PremiumizeClient.authorize(userPreferences.premiumizeApiToken);
  }

  if (userPreferences?.allDebridApiToken) {
    AllDebridClient.authorize(userPreferences.allDebridApiToken);
  }

  if (userPreferences?.torBoxApiToken) {
    TorBoxClient.authorize(userPreferences.torBoxApiToken);
  }

  GofileApi.initialize();

  if (
    userPreferences?.appendGlobalTrackersUrl &&
    userPreferences?.globalTrackersUrl
  ) {
    refreshGlobalTrackersUrlCache().catch((err) =>
      logger.warn("Failed to refresh global tracker URL cache on startup", err)
    );
  }

  Ludusavi.copyConfigFileToUserData();
  Ludusavi.copyBinaryToUserData();

  if (process.platform === "linux") {
    DeckyPlugin.checkAndUpdateIfOutdated();
    void UmuUpdater.checkForUpdates();
    // Like Heroic: refresh winetricks and download Proton-CachyOS-latest as
    // the default when no Proton build exists yet.
    setTimeout(() => {
      void ProtonManager.cleanupTemporaryFiles()
        .catch(() => undefined)
        .then(() => ProtonManager.ensureDefaultProton())
        .catch(() => undefined);
      void WineTools.ensureWinetricks().catch(() => undefined);
    }, LINUX_COMPAT_TOOLS_STARTUP_DELAY_MS);
  }

  void watchSteamLibraries();
  void reconcileRecompilationDiscs();
  void syncRetroAchievementsEmulatorCredentials();

  await HydraApi.setupApi().then(async () => {
    void ScreenshotInputService.refreshFeatureFlag();
    try {
      await initializeEpicIntegration();
    } catch (err) {
      logger.warn("Epic integration initialization failed on startup", err);
    }
    uploadGamesBatch();

    const { syncDownloadSourcesFromApi } = await import("./services/user");
    void syncDownloadSourcesFromApi();

    // Check for new download options on startup (if enabled)
    (async () => {
      await migrateDownloadSources().catch((error) =>
        logger.error("Failed to migrate download sources", error)
      );
      await DownloadSourcesChecker.checkForChanges();
    })();

    initializeScreenshots();

    if (HydraApi.isLoggedIn()) {
      SSEClient.connect();
      void groupedSouvenirWorker.trigger();
      void startSteamSyncOnStartup();
      void startEpicSyncOnStartup();
    }
  });

  void recoverInterruptedInstallers().catch((error) => {
    logger.error(
      "[GameInstaller] Failed to recover interrupted installs",
      error
    );
  });

  const downloadToResume =
    await DownloadOrchestrator.bootstrapDownloadsOnStartup();
  const normalizedDownloads = await downloadsSublevel
    .values()
    .all()
    .then((games) => orderBy(games, "timestamp", "desc"));

  const downloadsToSeed: Download[] = [];

  for (const game of normalizedDownloads) {
    if (
      !game.shouldSeed ||
      game.downloader !== Downloader.Torrent ||
      game.progress !== 1 ||
      game.status !== "seeding" ||
      game.uri === null
    ) {
      continue;
    }

    if (!(await hasMissingSeedFiles(game))) {
      downloadsToSeed.push(game);
      continue;
    }

    const gameKey = levelKeys.game(game.shop, game.objectId);
    const expectedSize = game.selectedFilesSize ?? game.fileSize ?? 0;
    let progress = game.progress;

    if (game.folderName) {
      const downloadTargetPath = path.join(game.downloadPath, game.folderName);
      const currentSize = fs.existsSync(downloadTargetPath)
        ? await getDirSize(downloadTargetPath)
        : 0;
      progress =
        expectedSize > 0
          ? Math.min(currentSize / expectedSize, 1)
          : game.progress;
    }

    await downloadsSublevel.put(gameKey, {
      ...game,
      status: "paused",
      shouldSeed: false,
      queued: false,
      pinnedToHero: false,
      progress,
    });

    logger.warn(
      `[Startup] Seed files missing for ${gameKey}; seeding was disabled`
    );
  }

  await DownloadManager.initializeTorrentService(downloadsToSeed);

  if (downloadToResume) {
    const resume =
      downloadToResume.downloader === Downloader.Torrent
        ? DownloadOrchestrator.resumeTorrentOnStartup(downloadToResume)
        : DownloadManager.startDownload(downloadToResume);
    await resume.catch(async (err) => {
      logger.error("Failed to auto-resume download:", err);
      if (isDebridPendingError(err, downloadToResume.downloader)) {
        await DownloadOrchestrator.saveAwaitingDebridDownload(downloadToResume);
      }
    });
  }

  WindowManager.sendDownloadsUpdated();

  startMainLoop();

  if (process.platform === "win32") {
    CommonRedistManager.downloadCommonRedist();
  }

  SystemPath.checkIfPathsAreAvailable();
};

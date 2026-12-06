import {
  app,
  BrowserWindow,
  crashReporter,
  dialog,
  net,
  powerMonitor,
  protocol,
} from "electron";
import updater from "electron-updater";
import i18n from "i18next";
import path from "node:path";
import url from "node:url";
import { electronApp, optimizer } from "@electron-toolkit/utils";
import {
  logger,
  clearGamesPlaytime,
  WindowManager,
  Lock,
  PowerSaveBlockerManager,
  DownloadOrchestrator,
  SSEClient,
  emulators,
  ScreenshotInputService,
} from "@main/services";
import resources from "@locales";
import { TorrentService } from "./services/torrent-service";
import { DownloadManager } from "./services/download/download-manager";
import { db, gamesSublevel, levelKeys } from "./level";
import { GameShop, UserPreferences } from "@types";
import {
  hasLaunchableExecutable,
  launchGame,
  openClassicsGame,
} from "./helpers";
import {
  flushScreenshotTelemetry,
  stopWaylandFocusWatch,
} from "./services/screenshots";
import { isWaylandSession } from "./services/linux-game-capture-session";
import { recompilationGameSessions } from "./services/game-running-state";
import { refreshPortableShortcutLauncher } from "./helpers/shortcut-launch";
import { lookupCachedPlatform } from "./events/library/get-library";
import { loadState } from "./main";
import {
  loadSocialWindowsBounds,
  restoreSocialWindows,
  saveSocialWindowsSession,
} from "./services/social-windows-session";
import {
  closeSteamOpenIdWindow,
  notifySteamConnectError,
  notifySteamConnected,
} from "./services/steam-integration/steam-store-session";
import {
  completeSteamOpenIdConnection,
  parseSteamOpenIdReturn,
} from "./services/steam-integration/steam-openid-return";
import { steamSyncOrchestrator } from "./services/steam-integration/steam-sync-orchestrator";
import { achievementNotificationPresenter } from "./services/achievement-notification-presenter-electron";
import {
  initializeEpicIntegration,
  shutdownEpicIntegration,
  suspendEpicPlaytime,
  resumeEpicPlaytime,
} from "./services/epic";
import { removeAppImageLibraryPath } from "./helpers/remove-appimage-library-path";
import {
  STARTED_BY_WAITER_ENV,
  STEAM_LAUNCH_ADDITIONAL_DATA_KEY,
  STEAM_LAUNCH_TOKEN_ARG,
  isSteamLaunchDeepLink,
  isValidSteamLaunchToken,
} from "./steam-launch/handoff";
import { runSteamLaunchWaiter } from "./steam-launch/waiter";
import { startSteamLaunchSession } from "./steam-launch/session";

if (process.platform === "linux") removeAppImageLibraryPath();

crashReporter.start({
  uploadToServer: false,
});

const { autoUpdater } = updater;

autoUpdater.setFeedURL({
  provider: "github",
  owner: "hydralauncher",
  repo: "hydra",
});

autoUpdater.logger = logger;

// A Steam shortcut started this process: hand the launch to Hydra and stay
// alive until the game closes, instead of becoming a second Hydra.
// A Hydra the waiter started carries the token: it is the real Hydra.
const isStartedForSteamLaunch = process.argv.some((arg) =>
  arg.startsWith(STEAM_LAUNCH_TOKEN_ARG)
);
const steamLaunchDeepLink =
  process.platform === "linux" && !isStartedForSteamLaunch
    ? process.argv.find((arg) => isSteamLaunchDeepLink(arg))
    : undefined;
const isSteamLaunchWaiter = Boolean(steamLaunchDeepLink);

if (steamLaunchDeepLink) {
  // Loading the app opened the library database; release it first, or the
  // Hydra this process may start could not open it.
  void db
    .close()
    .catch(() => undefined)
    .finally(() => runSteamLaunchWaiter(steamLaunchDeepLink));
} else {
  // The marker only guards the start itself: games, Steam (via steam://) or
  // anything else this Hydra starts must not inherit it, or later Steam
  // shortcut launches would refuse to start Hydra.
  delete process.env[STARTED_BY_WAITER_ENV];
  const gotTheLock = app.requestSingleInstanceLock();
  if (!gotTheLock) app.quit();
}

if (process.platform === "linux") {
  app.commandLine.appendSwitch("ozone-platform-hint", "auto");
  if (isWaylandSession()) {
    app.commandLine.appendSwitch("enable-features", "GlobalShortcutsPortal");
  }
}

i18n.init({
  resources,
  lng: "en",
  fallbackLng: "en",
  interpolation: {
    escapeValue: false,
  },
});

const PROTOCOL = "hydralauncher";

// Register the custom schemes as privileged so the renderer can fetch them
// (supportFetchAPI) and use the results on a canvas without tainting it
// (corsEnabled). Must run before the app is ready.
protocol.registerSchemesAsPrivileged([
  {
    scheme: "local",
    privileges: { supportFetchAPI: true, corsEnabled: true, stream: true },
  },
  {
    scheme: "gradient",
    privileges: { supportFetchAPI: true, corsEnabled: true },
  },
]);

if (process.defaultApp) {
  if (process.argv.length >= 2) {
    app.setAsDefaultProtocolClient(PROTOCOL, process.execPath, [
      path.resolve(process.argv[1]),
    ]);
  }
} else {
  app.setAsDefaultProtocolClient(PROTOCOL);
}

const initializeApp = async () => {
  if (isSteamLaunchWaiter) return;
  refreshPortableShortcutLauncher();
  electronApp.setAppUserModelId("gg.hydralauncher.hydra");

  logger.info("Crash dumps directory", app.getPath("crashDumps"));

  protocol.handle("local", (request) => {
    const filePath = request.url.slice("local:".length);
    return net.fetch(url.pathToFileURL(decodeURI(filePath)).toString());
  });

  protocol.handle("gradient", (request) => {
    const gradientCss = decodeURIComponent(
      request.url.slice("gradient:".length)
    );

    // Parse gradient CSS safely without regex to prevent ReDoS
    let direction = "45deg";
    let color1 = "#4a90e2";
    let color2 = "#7b68ee";

    // Simple string parsing approach - more secure than regex
    if (
      gradientCss.startsWith("linear-gradient(") &&
      gradientCss.endsWith(")")
    ) {
      const content = gradientCss.slice(16, -1); // Remove "linear-gradient(" and ")"
      const parts = content.split(",").map((part) => part.trim());

      if (parts.length >= 3) {
        direction = parts[0];
        color1 = parts[1];
        color2 = parts[2];
      }
    }

    let x1 = "0%",
      y1 = "0%",
      x2 = "100%",
      y2 = "100%";

    if (direction === "to right") {
      y2 = "0%";
    } else if (direction === "to bottom") {
      x2 = "0%";
    } else if (direction === "45deg") {
      y1 = "100%";
      y2 = "0%";
    } else if (direction === "225deg") {
      x1 = "100%";
      x2 = "0%";
    } else if (direction === "315deg") {
      x1 = "100%";
      y1 = "100%";
      x2 = "0%";
      y2 = "0%";
    }
    // Note: "135deg" case removed as it uses all default values

    const svgContent = `
      <svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300">
        <defs>
          <linearGradient id="grad" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}">
            <stop offset="0%" style="stop-color:${color1};stop-opacity:1" />
            <stop offset="100%" style="stop-color:${color2};stop-opacity:1" />
          </linearGradient>
        </defs>
        <rect width="100%" height="100%" fill="url(#grad)" />
      </svg>
    `;

    return new Response(svgContent, {
      headers: { "Content-Type": "image/svg+xml" },
    });
  });

  await WindowManager.loadWindowDecorationsPreference();

  try {
    await loadState();
  } catch (error) {
    logger.error("Failed to load app state during startup", error);
  }
  // Optional integration failures must not interrupt launcher startup.
  await initializeEpicIntegration().catch((error) => {
    logger.warn("Epic integration initialization unavailable", error);
  });

  // Suspend can outlive the 60s stall watchdog; reconnect right away instead
  powerMonitor.on("suspend", suspendEpicPlaytime);
  powerMonitor.on("resume", () => {
    resumeEpicPlaytime();
    SSEClient.reconnectNow();
    DownloadOrchestrator.onNetworkStatusChanged({
      online: true,
      switched: true,
    });
  });

  const language = await db
    .get<string, string>(levelKeys.language, {
      valueEncoding: "utf8",
    })
    .catch(() => "en");

  if (language) i18n.changeLanguage(language);

  // Check if starting from a "run" deep link - don't show main window in that case
  const deepLinkArg = process.argv.find((arg) =>
    arg.startsWith("hydralauncher://")
  );
  const forceBigPicture = process.argv.includes("--big-picture");

  await loadSocialWindowsBounds();

  if (
    !process.argv.includes("--hidden") &&
    !isBackgroundDeepLink(deepLinkArg, COLD_START_BACKGROUND_DEEP_LINK_HOSTS)
  ) {
    WindowManager.createMainWindow({ forceBigPicture });
    if (!forceBigPicture) void restoreSocialWindows();
  }

  WindowManager.createSystemTray(language || "en");

  if (deepLinkArg) {
    const tokenArg = process.argv.find((arg) =>
      arg.startsWith(STEAM_LAUNCH_TOKEN_ARG)
    );
    if (tokenArg) {
      // A one-time Steam launch: a restart that reuses argv must not start
      // the game again.
      process.argv = process.argv.filter(
        (arg) => arg !== tokenArg && arg !== deepLinkArg
      );
    }
    handleDeepLinkPath(
      deepLinkArg,
      tokenArg?.slice(STEAM_LAUNCH_TOKEN_ARG.length)
    );
  }
};

app.on("browser-window-created", (_, window) => {
  optimizer.watchWindowShortcuts(window);
});

app.on("child-process-gone", (_event, details) => {
  logger.error("Child process gone", {
    type: details.type,
    reason: details.reason,
    exitCode: details.exitCode,
    serviceName: details.serviceName,
    name: details.name,
  });
});

app.on("render-process-gone", (_event, _webContents, details) => {
  logger.error("Render process gone", {
    reason: details.reason,
    exitCode: details.exitCode,
  });
});

const COLD_START_BACKGROUND_DEEP_LINK_HOSTS = new Set(["run"]);
const RUNNING_BACKGROUND_DEEP_LINK_HOSTS = new Set(["run", "screenshot"]);

const isBackgroundDeepLink = (
  uri: string | undefined,
  backgroundHosts: ReadonlySet<string>
) => {
  if (!uri) return false;

  try {
    return backgroundHosts.has(new URL(uri).host);
  } catch {
    return false;
  }
};

const handleRunGame = async (
  shop: GameShop,
  objectId: string,
  fromSteam = false
) => {
  const gameKey = levelKeys.game(shop, objectId);
  const game = await gamesSublevel.get(gameKey);

  if (!game) {
    logger.error("Game not found", { shop, objectId });
    return;
  }

  const userPreferences = await db.get<string, UserPreferences | null>(
    levelKeys.userPreferences,
    { valueEncoding: "json" }
  );

  // Only open main window if setting is disabled. Steam launches stay in the
  // background like Heroic's --no-gui.
  if (!fromSteam && !userPreferences?.hideToTrayOnGameStart) {
    WindowManager.createMainWindow();
  }

  if (shop === "launchbox") {
    if (!game.platform) {
      const cachedPlatform = await lookupCachedPlatform(gameKey);
      if (cachedPlatform) {
        game.platform = cachedPlatform;
        await gamesSublevel.put(gameKey, game).catch(() => {});
      }
    }
    await openClassicsGame(shop, objectId).catch((error) => {
      if (
        (error as { code?: string }).code !== "RECOMPILATION_ALREADY_RUNNING"
      ) {
        throw error;
      }
    });
    return;
  }

  if (!game.executablePath) {
    logger.error("Game has no executable path", { shop, objectId });
    if (fromSteam) await showGameWithMissingExecutable(game);
    return;
  }

  const pid = await launchGame({
    shop,
    objectId,
    executablePath: game.executablePath,
    launchOptions: game.launchOptions,
  });

  if (
    fromSteam &&
    pid == null &&
    !hasLaunchableExecutable(game.executablePath)
  ) {
    await showGameWithMissingExecutable(game);
  }
};

/**
 * Steam launches keep Hydra hidden, so its "executable not found" toast has
 * no window to appear in: open the game's page instead, and end Steam's
 * session right away rather than after the detection grace period.
 */
const showGameWithMissingExecutable = async (game: {
  shop: GameShop;
  objectId: string;
  title: string;
}) => {
  await WindowManager.createMainWindow();
  WindowManager.redirect(
    `game/${game.shop}/${game.objectId}?${new URLSearchParams({ title: game.title })}`
  );
  throw new Error("Game executable not found");
};

const handleRunDeepLink = (url: URL, steamLaunchToken?: unknown) => {
  const shop = url.searchParams.get("shop") as GameShop | null;
  const objectId = url.searchParams.get("objectId");
  if (!shop || !objectId) return;

  if (isValidSteamLaunchToken(steamLaunchToken)) {
    void startSteamLaunchSession(steamLaunchToken, shop, objectId, () =>
      handleRunGame(shop, objectId, true)
    ).catch((error) => {
      logger.error("Failed to launch game from Steam", error);
    });
    return;
  }

  void handleRunGame(shop, objectId).catch((error) => {
    logger.error("Failed to launch game from deep link", error);
    WindowManager.createMainWindow();
  });
};

const handleDeepLinkPath = (uri?: string, steamLaunchToken?: unknown) => {
  if (!uri) return;

  try {
    const url = new URL(uri);

    if (url.host === "screenshot") {
      ScreenshotInputService.trigger("deeplink");
      return;
    }

    if (url.host === "run") {
      handleRunDeepLink(url, steamLaunchToken);
      return;
    }

    if (url.host === "install-source") {
      WindowManager.redirect(`settings${url.search}`);
      return;
    }

    if (url.host === "profile") {
      const userId = url.searchParams.get("userId");

      if (userId) {
        WindowManager.redirect(`profile/${userId}`);
      }

      return;
    }

    if (url.host === "install-theme") {
      const themeName = url.searchParams.get("theme");
      const authorId = url.searchParams.get("authorId");
      const authorName = url.searchParams.get("authorName");

      if (themeName && authorId && authorName) {
        WindowManager.redirect(
          `settings?theme=${themeName}&authorId=${authorId}&authorName=${authorName}`
        );
      }

      return;
    }

    if (url.host === "steam-connected") {
      closeSteamOpenIdWindow();
      const result = parseSteamOpenIdReturn(uri);
      if (result?.kind === "error") {
        notifySteamConnectError(result.code);
        return;
      }
      completeSteamOpenIdConnection({
        clearReconnectRequired: () =>
          steamSyncOrchestrator.clearReconnectRequired(),
        notifyConnected: notifySteamConnected,
      });
    }
  } catch (error) {
    logger.error("Error handling deep link", uri, error);
  }
};

app.on("second-instance", (_event, commandLine, _cwd, additionalData) => {
  const deepLink = commandLine.find((arg) =>
    arg.startsWith("hydralauncher://")
  );
  const forceBigPicture = commandLine.includes("--big-picture");

  // Check if this is a "run" deep link - don't show main window in that case
  if (!isBackgroundDeepLink(deepLink, RUNNING_BACKGROUND_DEEP_LINK_HOSTS)) {
    if (WindowManager.mainWindow) {
      if (WindowManager.mainWindow.isMinimized())
        WindowManager.mainWindow.restore();

      WindowManager.mainWindow.focus();
      if (forceBigPicture) {
        void WindowManager.openBigPictureWindow();
      }
    } else {
      WindowManager.createMainWindow({ forceBigPicture });
    }
  }

  handleDeepLinkPath(
    deepLink,
    (additionalData as Record<string, unknown> | undefined)?.[
      STEAM_LAUNCH_ADDITIONAL_DATA_KEY
    ]
  );
});

app.on("open-url", (_event, url) => {
  handleDeepLinkPath(url);
});

// Quit when all windows are closed, except on macOS. There, it's common
// for applications and their menu bar to stay active until the user quits
// explicitly with Cmd + Q.
app.on("window-all-closed", () => {
  WindowManager.clearMainWindow();
});

const SCREENSHOT_TELEMETRY_QUIT_FLUSH_TIMEOUT_MS = 2_000;

const saveRecompilationPlaytimeOnQuit = async () => {
  if (recompilationGameSessions.size === 0) return;
  const session = await import("./events/recompilation/recompilation-session");
  await session.saveRecompilationPlaytimeOnQuit();
};

let canAppBeClosed = false;
let isAppClosing = false;

app.on("before-quit", async (e) => {
  if (isSteamLaunchWaiter) return;
  if (!canAppBeClosed) {
    e.preventDefault();
    if (isAppClosing) return;
    isAppClosing = true;
    await saveSocialWindowsSession();
    try {
      await shutdownEpicIntegration();
    } catch {
      isAppClosing = false;
      logger.error(
        "Epic operation shutdown is unconfirmed; application remains open"
      );
      dialog.showErrorBox(
        i18n.t("settings.epic_games"),
        i18n.t("settings.epic_shutdown_failed")
      );
      return;
    }
    DownloadOrchestrator.cancelPendingDebridPreparations();
    PowerSaveBlockerManager.reset();
    ScreenshotInputService.shutdown();
    try {
      await DownloadManager.pauseDownload();
    } catch (error) {
      logger.error("Could not save active download before quitting", error);
    }
    const results = await Promise.allSettled([
      Lock.releaseLock(),
      TorrentService.shutdown(),
      clearGamesPlaytime(),
      saveRecompilationPlaytimeOnQuit(),
      emulators.stopAllEmulatorSouvenirCaptureSessions(),
      flushScreenshotTelemetry(SCREENSHOT_TELEMETRY_QUIT_FLUSH_TIMEOUT_MS),
    ]);
    for (const result of results) {
      if (result.status === "rejected") {
        logger.error("Application shutdown cleanup failed", result.reason);
      }
    }
    achievementNotificationPresenter.shutdown();
    canAppBeClosed = true;
    app.quit();
  }
});

app.on("will-quit", () => {
  logger.info("Application will quit");
  stopWaylandFocusWatch();
});

app.on("activate", () => {
  // On OS X it's common to re-create a window in the app when the
  // dock icon is clicked and there are no other windows open.
  if (BrowserWindow.getAllWindows().length === 0) {
    WindowManager.createMainWindow();
  }
});

// Some Electron APIs can only be used after initialization finishes.
// Top-level await blocks Electron startup when running through electron-vite.
app.once("ready", initializeApp);

// In this file you can include the rest of your app's specific main process
// code. You can also put them in separate files and import them here.

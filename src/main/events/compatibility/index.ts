import { shell } from "electron";
import { logsPath } from "@main/constants";
import { CompatLog, ProtonManager, WineTools, logger } from "@main/services";
import type { GameShop, ProtonFlavor } from "@types";
import { registerEvent } from "../register-event";

/**
 * Proton manager, Wine tools and compatibility logs only exist on Linux; on
 * Windows and macOS none of these IPC handlers are registered.
 */
const registerLinuxEvent: typeof registerEvent = (...args) => {
  if (process.platform === "linux") registerEvent(...args);
};

const PROTON_FLAVORS = new Set<string>(["proton-cachyos", "ge-proton"]);

const assertFlavor = (flavor: string): ProtonFlavor => {
  if (!PROTON_FLAVORS.has(flavor)) {
    throw new Error(`Unknown Proton flavor: ${flavor}`);
  }
  return flavor as ProtonFlavor;
};

/** Wraps tool events so failures always reach the activity log and the UI. */
const withErrorLog =
  <Args extends unknown[], Result>(
    label: string,
    handler: (...args: Args) => Promise<Result>
  ) =>
  async (_event: Electron.IpcMainInvokeEvent, ...args: Args) => {
    try {
      return { ok: true as const, data: await handler(...args) };
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      if (message !== "cancelled") {
        CompatLog.error("wine-tools", `${label}: ${message}`);
        logger.error(label, error);
      }
      return { ok: false as const, error: message };
    }
  };

/* Proton manager ---------------------------------------------------------- */

registerLinuxEvent("getProtonManagerState", () => ProtonManager.getState());

registerLinuxEvent("listInstalledProtonTools", () =>
  ProtonManager.listInstalled()
);

registerLinuxEvent(
  "listProtonReleases",
  withErrorLog(
    "Could not fetch Proton releases",
    (flavor: string, force?: boolean) =>
      ProtonManager.listReleases(assertFlavor(flavor), Boolean(force))
  )
);

registerLinuxEvent(
  "installProtonRelease",
  withErrorLog("Proton install failed", (flavor: string, tag: string) =>
    ProtonManager.install(assertFlavor(flavor), tag)
  )
);

registerLinuxEvent(
  "cancelProtonInstall",
  (_event, flavor: string, version: string) =>
    ProtonManager.cancelInstall(assertFlavor(flavor), version)
);

registerLinuxEvent("getActiveProtonInstalls", () =>
  ProtonManager.getActiveInstalls()
);

registerLinuxEvent(
  "removeProtonTool",
  withErrorLog("Could not remove Proton build", (locationPath: string) =>
    ProtonManager.remove(locationPath)
  )
);

registerLinuxEvent("openProtonFolder", (_event, folderPath: string) =>
  ProtonManager.openFolder(folderPath)
);

/* Per-game Wine tools ------------------------------------------------------ */

registerLinuxEvent(
  "runGameWinecfg",
  withErrorLog("Could not open winecfg", (shop: GameShop, objectId: string) =>
    WineTools.runWinecfg(shop, objectId)
  )
);

registerLinuxEvent(
  "getGameWinetricksCatalog",
  withErrorLog(
    "Could not load winetricks components",
    (shop: GameShop, objectId: string) =>
      WineTools.getWinetricksCatalog(shop, objectId)
  )
);

registerLinuxEvent(
  "installGameWinetricksVerbs",
  withErrorLog(
    "winetricks failed",
    (shop: GameShop, objectId: string, verbs: string[]) =>
      WineTools.installWinetricksVerbs(shop, objectId, verbs)
  )
);

registerLinuxEvent(
  "openGameWinetricksGui",
  withErrorLog(
    "Could not open winetricks",
    (shop: GameShop, objectId: string) =>
      WineTools.openWinetricksGui(shop, objectId)
  )
);

registerLinuxEvent(
  "runExecutableInGamePrefix",
  withErrorLog(
    "Could not run executable in prefix",
    (shop: GameShop, objectId: string, executablePath: string) =>
      WineTools.runExecutable(shop, objectId, executablePath)
  )
);

registerLinuxEvent(
  "killGameWineserver",
  withErrorLog(
    "Could not stop Wine processes",
    (shop: GameShop, objectId: string) =>
      WineTools.killWineserver(shop, objectId)
  )
);

registerLinuxEvent(
  "openGameWinePrefixFolder",
  withErrorLog(
    "Could not open prefix folder",
    (shop: GameShop, objectId: string) =>
      WineTools.openPrefixFolder(shop, objectId)
  )
);

/* Logs ---------------------------------------------------------------------- */

registerLinuxEvent("getCompatLogEntries", () => CompatLog.getEntries());

registerLinuxEvent("clearCompatLogEntries", () => {
  CompatLog.clear();
  return true;
});

registerLinuxEvent("listLogFiles", () => CompatLog.listLogFiles());

registerLinuxEvent(
  "readLogFile",
  (_event, name: string, offset?: number | null) =>
    CompatLog.readLogFile(name, offset)
);

registerLinuxEvent("openLogsFolder", async () => {
  const error = await shell.openPath(logsPath);
  return !error;
});

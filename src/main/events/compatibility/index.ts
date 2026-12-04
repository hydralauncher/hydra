import { shell } from "electron";
import { logsPath } from "@main/constants";
import { CompatLog, ProtonManager, WineTools, logger } from "@main/services";
import type { GameShop, ProtonFlavor } from "@types";
import { registerEvent } from "../register-event";

const PROTON_FLAVORS: ProtonFlavor[] = ["proton-cachyos", "ge-proton"];

const assertFlavor = (flavor: string): ProtonFlavor => {
  if (!PROTON_FLAVORS.includes(flavor as ProtonFlavor)) {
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

registerEvent("getProtonManagerState", () => ProtonManager.getState());

registerEvent("listInstalledProtonTools", () => ProtonManager.listInstalled());

registerEvent(
  "listProtonReleases",
  withErrorLog(
    "Could not fetch Proton releases",
    (flavor: string, force?: boolean) =>
      ProtonManager.listReleases(assertFlavor(flavor), Boolean(force))
  )
);

registerEvent(
  "installProtonRelease",
  withErrorLog("Proton install failed", (flavor: string, tag: string) =>
    ProtonManager.install(assertFlavor(flavor), tag)
  )
);

registerEvent(
  "cancelProtonInstall",
  (_event, flavor: string, version: string) =>
    ProtonManager.cancelInstall(assertFlavor(flavor), version)
);

registerEvent("getActiveProtonInstalls", () =>
  ProtonManager.getActiveInstalls()
);

registerEvent(
  "removeProtonTool",
  withErrorLog("Could not remove Proton build", (locationPath: string) =>
    ProtonManager.remove(locationPath)
  )
);

registerEvent("openProtonFolder", async (_event, folderPath: string) => {
  const error = await shell.openPath(folderPath);
  return !error;
});

/* Per-game Wine tools ------------------------------------------------------ */

registerEvent(
  "runGameWinecfg",
  withErrorLog("Could not open winecfg", (shop: GameShop, objectId: string) =>
    WineTools.runWinecfg(shop, objectId)
  )
);

registerEvent(
  "getGameWinetricksCatalog",
  withErrorLog(
    "Could not load winetricks components",
    (shop: GameShop, objectId: string) =>
      WineTools.getWinetricksCatalog(shop, objectId)
  )
);

registerEvent(
  "installGameWinetricksVerbs",
  withErrorLog(
    "winetricks failed",
    (shop: GameShop, objectId: string, verbs: string[]) =>
      WineTools.installWinetricksVerbs(shop, objectId, verbs)
  )
);

registerEvent(
  "openGameWinetricksGui",
  withErrorLog(
    "Could not open winetricks",
    (shop: GameShop, objectId: string) =>
      WineTools.openWinetricksGui(shop, objectId)
  )
);

registerEvent(
  "runExecutableInGamePrefix",
  withErrorLog(
    "Could not run executable in prefix",
    (shop: GameShop, objectId: string, executablePath: string) =>
      WineTools.runExecutable(shop, objectId, executablePath)
  )
);

registerEvent(
  "killGameWineserver",
  withErrorLog(
    "Could not stop Wine processes",
    (shop: GameShop, objectId: string) =>
      WineTools.killWineserver(shop, objectId)
  )
);

registerEvent(
  "openGameWinePrefixFolder",
  withErrorLog(
    "Could not open prefix folder",
    (shop: GameShop, objectId: string) =>
      WineTools.openPrefixFolder(shop, objectId)
  )
);

/* Logs ---------------------------------------------------------------------- */

registerEvent("getCompatLogEntries", () => CompatLog.getEntries());

registerEvent("clearCompatLogEntries", () => {
  CompatLog.clear();
  return true;
});

registerEvent("listLogFiles", () => CompatLog.listLogFiles());

registerEvent("readLogFile", (_event, name: string, offset?: number | null) =>
  CompatLog.readLogFile(name, offset)
);

registerEvent("openLogsFolder", async () => {
  const error = await shell.openPath(logsPath);
  return !error;
});

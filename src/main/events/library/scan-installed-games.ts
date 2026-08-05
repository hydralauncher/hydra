import fs from "node:fs";
import { t } from "i18next";
import { registerEvent } from "../register-event";
import { findGameExecutableInFolder } from "@main/helpers/find-game-executable";
import type { KnownGameExecutable } from "@main/helpers/game-executable-ranking";
import { updateGameExecutablePath } from "@main/helpers/update-executable-path";
import { gamesSublevel } from "@main/level";
import {
  GameExecutables,
  LocalNotificationManager,
  logger,
  WindowManager,
} from "@main/services";
import { runAutomaticCloudSaveSync } from "@main/services/cloud-save";

const SCAN_DIRECTORIES = [
  String.raw`C:\Games`,
  String.raw`D:\Games`,
  String.raw`C:\Program Files (x86)\Steam\steamapps\common`,
  String.raw`C:\Program Files\Steam\steamapps\common`,
  String.raw`C:\Program Files (x86)\sourceTwo-Repacks`,
];

interface FoundGame {
  title: string;
  executablePath: string;
}

interface ScanResult {
  foundGames: FoundGame[];
  total: number;
}

async function searchInDirectories(
  executables: KnownGameExecutable[],
  directories: string[]
): Promise<string | null> {
  for (const scanDir of directories) {
    if (!fs.existsSync(scanDir)) continue;

    const foundPath = await findGameExecutableInFolder(
      scanDir,
      executables,
      "library"
    );
    if (foundPath) return foundPath;
  }
  return null;
}

async function publishScanNotification(foundCount: number): Promise<void> {
  const hasFoundGames = foundCount > 0;

  await LocalNotificationManager.createNotification(
    "SCAN_GAMES_COMPLETE",
    t(
      hasFoundGames
        ? "scan_games_complete_title"
        : "scan_games_no_results_title",
      { ns: "notifications" }
    ),
    t(
      hasFoundGames
        ? "scan_games_complete_description"
        : "scan_games_no_results_description",
      { ns: "notifications", count: foundCount }
    ),
    { url: "/library?openScanModal=true" }
  );
}

const scanInstalledGames = async (
  _event: Electron.IpcMainInvokeEvent,
  additionalDirectories: string[] = [],
  includeDefaultDirectories = true
): Promise<ScanResult> => {
  const baseDirectories = includeDefaultDirectories ? SCAN_DIRECTORIES : [];
  const scanDirectories = [
    ...new Set([...baseDirectories, ...additionalDirectories]),
  ];

  const games = await gamesSublevel
    .iterator()
    .all()
    .then((results) =>
      results
        .filter(
          ([_key, game]) => game.isDeleted === false && game.shop !== "custom"
        )
        .map(([key, game]) => ({ key, game }))
    );

  const foundGames: FoundGame[] = [];
  const gamesToScan = games.filter((g) => !g.game.executablePath);

  for (const { key, game } of gamesToScan) {
    const executables = GameExecutables.getExecutablesForGame(game.objectId);

    if (!executables || executables.length === 0) continue;

    const foundPath = await searchInDirectories(executables, scanDirectories);

    if (foundPath) {
      await gamesSublevel.put(key, updateGameExecutablePath(game, foundPath));
      void runAutomaticCloudSaveSync(
        game.objectId,
        game.shop,
        "environment-changed"
      );

      logger.info(
        `[ScanInstalledGames] Found executable for ${game.objectId}: ${foundPath}`
      );

      foundGames.push({ title: game.title, executablePath: foundPath });
    }
  }

  WindowManager.sendToAppWindows("on-library-batch-complete");
  await publishScanNotification(foundGames.length);

  return { foundGames, total: gamesToScan.length };
};

registerEvent("scanInstalledGames", scanInstalledGames);

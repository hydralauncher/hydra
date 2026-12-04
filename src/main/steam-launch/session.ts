import type { GameShop } from "@types";
import { levelKeys } from "@main/level";
import {
  isGameRunning,
  launchedGamePids,
  logger,
  setLaunchEnvOverride,
  takeLaunchEnvOverride,
} from "@main/services";
import { closeGameProcess } from "@main/events/library/close-game";
import {
  consumeSteamLaunchStop,
  isProcessAlive,
  readSteamLaunchRequest,
  removeSteamLaunchFiles,
  writeSteamLaunchStatus,
} from "./handoff";

const POLL_INTERVAL_MS = 2_000;
/** After the launch call returns, how long the game may take to appear. */
const DETECTION_GRACE_MS = 3 * 60_000;
/** Same, when the launch did not even produce a process. */
const NO_PROCESS_GRACE_MS = 45_000;
/** Consecutive "not running" polls before the game counts as closed. */
const EXIT_POLLS = 3;

const activeTokens = new Set<string>();

/**
 * Hydra's side of a Steam shortcut launch: starts the game with Steam's
 * environment and reports launching -> running -> exited to the process
 * Steam is watching.
 */
export const startSteamLaunchSession = async (
  token: string,
  shop: GameShop,
  objectId: string,
  launch: () => Promise<void>
) => {
  if (activeTokens.has(token)) return;
  const request = readSteamLaunchRequest(token);
  if (!request) {
    logger.warn("Steam launch request not found", { token });
    await launch();
    return;
  }

  activeTokens.add(token);
  const gameKey = levelKeys.game(shop, objectId);
  logger.info("[steam-shortcut]", "Steam asked Hydra to start the game", {
    objectId,
  });
  writeSteamLaunchStatus(token, { state: "launching" });
  setLaunchEnvOverride(gameKey, request.env);

  const finish = (
    state: "exited" | "failed",
    message?: string,
    keepFiles = false
  ) => {
    clearInterval(interval);
    activeTokens.delete(token);
    if (keepFiles) {
      writeSteamLaunchStatus(token, { state, message });
    } else {
      removeSteamLaunchFiles(token);
    }
  };

  let launchedAt: number | null = null;
  let seenRunning = false;
  let missedPolls = 0;

  const interval = setInterval(() => {
    if (consumeSteamLaunchStop(token)) {
      logger.info("[steam-shortcut]", "Steam stopped the game", { objectId });
      void closeGameProcess(shop, objectId).catch((error) =>
        logger.error("Failed to close game stopped from Steam", error)
      );
    }

    if (!isProcessAlive(request.waiterPid)) {
      // Steam no longer waits for this session.
      finish("exited");
      return;
    }

    const running =
      isGameRunning(objectId, shop) ||
      isProcessAlive(launchedGamePids.get(gameKey));

    if (running) {
      if (!seenRunning) {
        logger.info(
          "[steam-shortcut]",
          "Game is running; Steam shows it as running",
          { objectId }
        );
        writeSteamLaunchStatus(token, { state: "running" });
      }
      seenRunning = true;
      missedPolls = 0;
      return;
    }

    if (seenRunning) {
      missedPolls += 1;
      if (missedPolls >= EXIT_POLLS) {
        logger.info(
          "[steam-shortcut]",
          "Game closed; ending the Steam session",
          { objectId }
        );
        finish("exited", undefined, true);
      }
      return;
    }

    const grace = launchedGamePids.has(gameKey)
      ? DETECTION_GRACE_MS
      : NO_PROCESS_GRACE_MS;
    if (launchedAt && Date.now() - launchedAt > grace) {
      logger.warn("[steam-shortcut]", "The game never appeared to start", {
        objectId,
      });
      finish("failed", "game did not start", true);
    }
  }, POLL_INTERVAL_MS);

  try {
    await launch();
    launchedAt = Date.now();
    // Not consumed when the launch path didn't use it; don't leak it into
    // a later launch from Hydra itself.
    takeLaunchEnvOverride(gameKey);
  } catch (error) {
    takeLaunchEnvOverride(gameKey);
    const message = error instanceof Error ? error.message : String(error);
    logger.error("[steam-shortcut]", `Launch from Steam failed: ${message}`, {
      objectId,
    });
    finish("failed", message, true);
    throw error;
  }
};

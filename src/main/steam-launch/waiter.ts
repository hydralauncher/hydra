import { app } from "electron";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";

import { getHydraExecutablePath } from "@main/helpers/hydra-executable-path";
import { logger } from "@main/services/logger";
import {
  STEAM_LAUNCH_ADDITIONAL_DATA_KEY,
  STEAM_LAUNCH_TOKEN_ARG,
  isProcessAlive,
  pickSteamEnv,
  readSteamLaunchStatus,
  removeSteamLaunchFiles,
  requestSteamLaunchStop,
  stripSteamEnv,
  writeSteamLaunchRequest,
} from "./handoff";

const STARTED_BY_WAITER_ENV = "HYDRA_STARTED_BY_STEAM_WAITER";
const POLL_INTERVAL_MS = 1_000;
/** Hydra has to pick the request up (cold start included) within this. */
const PICKUP_TIMEOUT_MS = 90_000;
/** Covers a first launch that downloads Proton and creates the prefix. */
const LAUNCH_TIMEOUT_MS = 20 * 60_000;

const log = (message: string) =>
  logger.info(`[steam-shortcut] [pid ${process.pid}] ${message}`);

/**
 * Runs in the process Steam starts for a Hydra shortcut. It hands the launch
 * to the running Hydra (starting one if needed) and then stays alive until
 * the game exits, so Steam sees the game as running.
 */
export const runSteamLaunchWaiter = (deepLink: string) => {
  const token = randomUUID();
  const startedAt = Date.now();

  writeSteamLaunchRequest(token, {
    deepLink,
    env: pickSteamEnv(process.env),
    waiterPid: process.pid,
    createdAt: startedAt,
  });

  const isOnlyInstance = app.requestSingleInstanceLock({
    [STEAM_LAUNCH_ADDITIONAL_DATA_KEY]: token,
  });

  if (isOnlyInstance && process.env[STARTED_BY_WAITER_ENV]) {
    // Never start Hydra from a process that a waiter started.
    log("Refusing to start Hydra again from a Hydra the waiter started");
    removeSteamLaunchFiles(token);
    app.exit(1);
    return;
  }

  if (isOnlyInstance) {
    // Hydra is not running: start it detached, without Steam's overlay
    // preload, so closing the game doesn't close Hydra (or vice versa).
    app.releaseSingleInstanceLock();
    const args = process.argv
      .slice(1)
      .filter(
        (arg) => arg !== deepLink && !arg.startsWith(STEAM_LAUNCH_TOKEN_ARG)
      );
    const child = spawn(
      getHydraExecutablePath(),
      [...args, deepLink, `${STEAM_LAUNCH_TOKEN_ARG}${token}`],
      {
        detached: true,
        stdio: "ignore",
        env: { ...stripSteamEnv(process.env), [STARTED_BY_WAITER_ENV]: "1" },
      }
    );
    child.on("error", (error) => log(`Could not start Hydra: ${error}`));
    child.unref();
    log("Steam started a game while Hydra was closed; starting Hydra");
  }

  let finished = false;
  const finish = (reason: string) => {
    if (finished) return;
    finished = true;
    log(`Steam session ended: ${reason}`);
    removeSteamLaunchFiles(token);
    app.exit(0);
  };

  // Steam's "Stop" button sends SIGTERM, which Electron turns into a normal
  // quit: ask Hydra to close the game on the way out.
  app.on("will-quit", () => {
    if (!finished) requestSteamLaunchStop(token);
  });

  setInterval(() => {
    const status = readSteamLaunchStatus(token);
    const elapsed = Date.now() - startedAt;

    if (!status) {
      if (elapsed > PICKUP_TIMEOUT_MS) finish("Hydra did not respond");
      return;
    }

    if (status.state === "exited") return finish("game closed");
    if (status.state === "failed") {
      const reason = status.message ? `: ${status.message}` : "";
      return finish(`launch failed${reason}`);
    }
    if (!isProcessAlive(status.hydraPid)) return finish("Hydra closed");
    if (status.state === "launching" && elapsed > LAUNCH_TIMEOUT_MS)
      finish("game did not start in time");
  }, POLL_INTERVAL_MS);
};

import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

/**
 * Root-owned directories searched for systemd-run. PATH is not used so a
 * writable directory on it can't shadow the real binary.
 */
const SYSTEMD_RUN_DIRS = [
  "/usr/bin",
  "/bin",
  "/usr/local/bin",
  "/run/current-system/sw/bin",
];

/** systemd only accepts variable names made of these characters. */
const ENV_NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;

const findSystemdRun = () =>
  SYSTEMD_RUN_DIRS.map((directory) => path.join(directory, "systemd-run")).find(
    (candidate) => {
      try {
        fs.accessSync(candidate, fs.constants.X_OK);
        return true;
      } catch {
        return false;
      }
    }
  ) ?? null;

/**
 * Arguments that make the user's systemd start `command` as its own
 * service. KillMode=process keeps the games Hydra starts alive when Hydra
 * itself exits, as they would be with a plain detached spawn.
 */
export const buildSystemdRunArgs = (
  unitName: string,
  command: string,
  args: string[],
  env: NodeJS.ProcessEnv
) => [
  "--user",
  "--quiet",
  "--collect",
  "--service-type=exec",
  `--unit=${unitName}`,
  "--property=KillMode=process",
  ...Object.entries(env)
    .filter(
      (entry): entry is [string, string] =>
        entry[1] !== undefined && ENV_NAME.test(entry[0])
    )
    .map(([key, value]) => `--setenv=${key}=${value}`),
  "--",
  command,
  ...args,
];

const spawnDetached = (
  command: string,
  args: string[],
  env: NodeJS.ProcessEnv,
  onError: (error: Error) => void
) => {
  const child = spawn(command, args, {
    detached: true,
    stdio: "ignore",
    env,
  });
  child.on("error", onError);
  child.unref();
};

/**
 * Starts a process that does not belong to the game Steam is tracking.
 *
 * Steam runs shortcuts under its `reaper`, a child subreaper: a detached
 * process is still reparented to it, so Steam would count Hydra as part of
 * the game (showing it as running until Hydra quits, and killing it on
 * "Stop"). Starting Hydra through the user's systemd puts it outside that
 * tree. Without systemd-run, or when it fails, falls back to a detached
 * spawn.
 */
export const startOutsideSteam = (options: {
  unitName: string;
  command: string;
  args: string[];
  env: NodeJS.ProcessEnv;
  log: (message: string) => void;
}) => {
  const { unitName, command, args, env, log } = options;
  const onError = (error: Error) => log(`Could not start Hydra: ${error}`);
  const fallback = (reason: string) => {
    log(`${reason}; starting Hydra directly`);
    spawnDetached(command, args, env, onError);
  };

  const systemdRun = findSystemdRun();
  if (!systemdRun) {
    spawnDetached(command, args, env, onError);
    return;
  }

  let settled = false;
  const child = spawn(
    systemdRun,
    buildSystemdRunArgs(unitName, command, args, env),
    { stdio: "ignore", env }
  );
  child.once("error", (error) => {
    if (settled) return;
    settled = true;
    fallback(`systemd-run failed (${error.message})`);
  });
  child.once("exit", (code) => {
    if (settled) return;
    settled = true;
    if (code === 0) log(`Started Hydra as systemd user unit ${unitName}`);
    else fallback(`systemd-run exited with code ${code}`);
  });
};

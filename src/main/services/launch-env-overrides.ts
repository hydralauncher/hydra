/**
 * Extra environment for the next launch of a game, keyed by game key. Used to
 * hand Steam's overlay / Steam Input / Game Mode variables to a game that a
 * Steam shortcut asked Hydra to start.
 */
const overrides = new Map<string, Record<string, string>>();

/** Launches that Steam stopped before the game process was started. */
const cancelledLaunches = new Set<string>();

export const setLaunchEnvOverride = (
  gameKey: string,
  env: Record<string, string>
) => {
  if (Object.keys(env).length) overrides.set(gameKey, env);
};

/**
 * Reads the override without consuming it, so a fallback launch path (e.g.
 * Wine after a failed umu attempt) still receives it. The Steam launch
 * session clears it with takeLaunchEnvOverride once the launch is done.
 */
export const getLaunchEnvOverride = (gameKey: string) =>
  overrides.get(gameKey) ?? {};

export const takeLaunchEnvOverride = (gameKey: string) => {
  const env = overrides.get(gameKey);
  overrides.delete(gameKey);
  return env ?? {};
};

export class LaunchCancelledError extends Error {
  constructor() {
    super("The launch was cancelled from Steam");
    this.name = "LaunchCancelledError";
  }
}

export const cancelPendingLaunch = (gameKey: string) => {
  cancelledLaunches.add(gameKey);
};

export const isPendingLaunchCancelled = (gameKey: string) =>
  cancelledLaunches.has(gameKey);

export const clearPendingLaunchCancellation = (gameKey: string) => {
  cancelledLaunches.delete(gameKey);
};

/** Called right before a game process is spawned. */
export const assertLaunchNotCancelled = (gameKey: string) => {
  if (cancelledLaunches.has(gameKey)) throw new LaunchCancelledError();
};

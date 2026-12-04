/**
 * Extra environment for the next launch of a game, keyed by game key. Used to
 * hand Steam's overlay / Steam Input / Game Mode variables to a game that a
 * Steam shortcut asked Hydra to start.
 */
const overrides = new Map<string, Record<string, string>>();

export const setLaunchEnvOverride = (
  gameKey: string,
  env: Record<string, string>
) => {
  if (Object.keys(env).length) overrides.set(gameKey, env);
};

export const takeLaunchEnvOverride = (gameKey: string) => {
  const env = overrides.get(gameKey);
  overrides.delete(gameKey);
  return env ?? {};
};

/**
 * Steam shortcuts on Linux start Hydra with this deep link instead of the
 * game's .exe (like Heroic does), so the game always runs with Hydra's
 * prefix and Proton. The process Steam starts stays alive for as long as
 * the game runs, so Steam shows it as running, tracks playtime and keeps
 * Game Mode on it.
 */
export const STEAM_LAUNCH_PARAM = "steam";
export const STEAM_LAUNCH_TOKEN_ARG = "--hydra-steam-launch=";
export const STEAM_LAUNCH_ADDITIONAL_DATA_KEY = "hydraSteamLaunchToken";

// Steam Play variables describe Steam's own compat setup; umu sets its own.
const EXCLUDED_STEAM_KEYS = new Set([
  "STEAM_COMPAT_DATA_PATH",
  "STEAM_COMPAT_INSTALL_PATH",
  "STEAM_COMPAT_LIBRARY_PATHS",
  "STEAM_COMPAT_TOOL_PATHS",
  "STEAM_COMPAT_APP_ID",
  "STEAM_COMPAT_SHADER_PATH",
  "STEAM_COMPAT_MOUNTS",
]);

const isSteamKey = (key: string) =>
  (/^(Steam|STEAM_)/.test(key) && !EXCLUDED_STEAM_KEYS.has(key)) ||
  key.startsWith("SDL_GAMECONTROLLER") ||
  key === "ENABLE_VK_LAYER_VALVE_steam_overlay_1";

export const pickSteamEnv = (env: NodeJS.ProcessEnv) => {
  const picked: Record<string, string> = {};
  for (const [key, value] of Object.entries(env)) {
    if (value === undefined) continue;
    if (isSteamKey(key)) picked[key] = value;
  }
  // Only the overlay renderer: anything else preloaded is not the game's.
  const overlay = env.LD_PRELOAD?.split(/[:\s]+/)
    .filter((entry) => entry.includes("gameoverlayrenderer"))
    .join(":");
  if (overlay) picked.LD_PRELOAD = overlay;
  return picked;
};

/** Environment for a Hydra started from Steam: without Steam's game hooks. */
export const stripSteamEnv = (env: NodeJS.ProcessEnv) => {
  const clean: NodeJS.ProcessEnv = {};
  for (const [key, value] of Object.entries(env)) {
    if (key === "LD_PRELOAD" || isSteamKey(key)) continue;
    clean[key] = value;
  }
  return clean;
};

export const isSteamLaunchDeepLink = (arg: string) => {
  if (!arg.startsWith("hydralauncher://")) return false;
  try {
    const url = new URL(arg);
    return (
      url.host === "run" && url.searchParams.get(STEAM_LAUNCH_PARAM) === "1"
    );
  } catch {
    return false;
  }
};

const TOKEN_PATTERN = /^[a-f0-9-]{36}$/;

export const isValidSteamLaunchToken = (token: unknown): token is string =>
  typeof token === "string" && TOKEN_PATTERN.test(token);

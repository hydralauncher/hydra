import fs from "node:fs";
import path from "node:path";
import { SystemPath } from "./system-path";

export const STEAM_ROOT_SEGMENTS = [
  [".steam", "steam"],
  [".local", "share", "Steam"],
  [".var", "app", "com.valvesoftware.Steam", ".local", "share", "Steam"],
  [".var", "app", "com.valvesoftware.Steam", "data", "Steam"],
  ["snap", "steam", "common", ".local", "share", "Steam"],
];

const HEROIC_CONFIG_SEGMENTS = [
  [".config", "heroic"],
  [".var", "app", "com.heroicgameslauncher.hgl", "config", "heroic"],
];

export const getSteamRoots = (homePath = SystemPath.getPath("home")) =>
  STEAM_ROOT_SEGMENTS.map((segments) => path.join(homePath, ...segments));

export const getSteamCompatibilityToolDirs = (
  homePath = SystemPath.getPath("home")
) => [
  ...getSteamRoots(homePath).map((root) =>
    path.join(root, "compatibilitytools.d")
  ),
  path.join("/usr", "share", "steam", "compatibilitytools.d"),
];

export const getHeroicProtonDirs = (homePath = SystemPath.getPath("home")) =>
  HEROIC_CONFIG_SEGMENTS.map((segments) =>
    path.join(homePath, ...segments, "tools", "proton")
  );

export const getHeroicWinetricksPaths = (
  homePath = SystemPath.getPath("home")
) =>
  HEROIC_CONFIG_SEGMENTS.map((segments) =>
    path.join(homePath, ...segments, "tools", "winetricks")
  );

export const getHydraToolsDir = () =>
  path.join(SystemPath.getPath("userData"), "tools");

export const getHydraProtonDir = () => path.join(getHydraToolsDir(), "proton");

/**
 * The compatibilitytools.d folder Steam actually reads. Installing there makes
 * the same build visible to Steam, Heroic ("Use Steam's compatibilitytools.d"),
 * Lutris, protontricks and Hydra, so nothing gets downloaded twice.
 */
export const getPreferredSteamCompatibilityToolsDir = (
  homePath = SystemPath.getPath("home")
) => {
  const roots = getSteamRoots(homePath);
  const existingRoot = roots.find((root) => {
    try {
      return fs.statSync(root).isDirectory();
    } catch {
      return false;
    }
  });

  const root = existingRoot ?? path.join(homePath, ".local", "share", "Steam");

  try {
    return path.join(fs.realpathSync(root), "compatibilitytools.d");
  } catch {
    return path.join(root, "compatibilitytools.d");
  }
};

/**
 * Identity of a directory independent of how it was reached. Paths alone are
 * not enough: on atomic distros /home is a bind mount of /var/home, so the
 * same folder can resolve to two different "real" paths.
 */
export const getDirectoryIdentity = async (directoryPath: string) => {
  const stat = await fs.promises.stat(directoryPath).catch(() => null);
  return stat ? `${stat.dev}:${stat.ino}` : directoryPath;
};

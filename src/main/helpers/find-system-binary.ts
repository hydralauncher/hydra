import fs from "node:fs";
import path from "node:path";

/**
 * Fixed, root-owned directories searched for system tools. PATH is not
 * consulted so a writable directory on it can't shadow a trusted binary.
 */
export const SYSTEM_BINARY_DIRS = [
  "/usr/local/bin",
  "/usr/bin",
  "/bin",
  "/run/current-system/sw/bin",
] as const;

export const findSystemBinary = (
  name: string,
  directories: readonly string[] = SYSTEM_BINARY_DIRS
): string | null => {
  for (const directory of directories) {
    const candidate = path.join(directory, name);
    try {
      fs.accessSync(candidate, fs.constants.X_OK);
      if (fs.statSync(candidate).isFile()) return candidate;
    } catch {
      // not here, keep looking
    }
  }
  return null;
};

import fs from "node:fs";
import path from "node:path";

import type { InstalledMod } from "../../../types/mods.types";
import { removeFileQuietly } from "../download-to-file.js";
import type { FileMove } from "./loaders.js";

export const DISABLED_SUFFIX = ".old";

export const exists = (p: string) =>
  fs.promises.access(p).then(
    () => true,
    () => false
  );

/** Lists regular files only, so symlinks in a package are never followed. */
export const walk = async (dir: string, base = dir): Promise<string[]> => {
  const out: string[] = [];
  for (const entry of await fs.promises.readdir(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...(await walk(full, base)));
    else if (entry.isFile())
      out.push(path.relative(base, full).split(path.sep).join("/"));
  }
  return out;
};

export const pruneEmptyDirs = async (startDir: string, stopAt: string) => {
  let dir = startDir;
  while (dir.startsWith(stopAt) && dir !== stopAt) {
    try {
      await fs.promises.rmdir(dir); // only succeeds when empty
    } catch {
      return;
    }
    dir = path.dirname(dir);
  }
};

/** Removes a mod's files (live or disabled) and restores files it replaced. */
export const removeInstalledFiles = async (
  gameDir: string,
  mod: Pick<InstalledMod, "files" | "backups">
) => {
  for (const rel of mod.files) {
    const target = path.join(gameDir, ...rel.split("/"));
    await removeFileQuietly(target);
    await removeFileQuietly(target + DISABLED_SUFFIX);
    await pruneEmptyDirs(path.dirname(target), gameDir);

    const backup = mod.backups[rel];
    if (backup && (await exists(backup))) {
      await fs.promises.mkdir(path.dirname(target), { recursive: true });
      await fs.promises.copyFile(backup, target);
      await removeFileQuietly(backup);
    }
  }
};

/** Thrown when copying failed midway; carries what was written so far. */
export class PartialInstallError extends Error {
  constructor(
    readonly record: InstalledMod,
    readonly original: unknown
  ) {
    super("Package install failed part-way");
    this.name = "PartialInstallError";
  }
}

export interface CommitPackageOptions {
  gameDir: string;
  tempDir: string;
  moves: FileMove[];
  step: { fullName: string; version: string; isDependency: boolean };
  previous: InstalledMod | undefined;
  /** Files owned by other installed mods (never backed up as "foreign"). */
  ownedByOthers: ReadonlySet<string>;
  backupPathFor: (rel: string) => string;
}

/**
 * Copies a package into the game folder and returns its install record.
 *
 * The previous version (if any) is left untouched until every new file has
 * been copied, so a failure cannot leave the mod half-removed. If copying
 * fails, a PartialInstallError carries a record of everything written so the
 * caller can persist it and the mod can still be uninstalled cleanly.
 */
export const commitPackageFiles = async ({
  gameDir,
  tempDir,
  moves,
  step,
  previous,
  ownedByOthers,
  backupPathFor,
}: CommitPackageOptions): Promise<InstalledMod> => {
  const previousFiles = new Set(previous?.files ?? []);
  const written: string[] = [];
  const newBackups: Record<string, string> = {};

  try {
    for (const move of moves) {
      const dest = path.join(gameDir, ...move.to.split("/"));
      await fs.promises.mkdir(path.dirname(dest), { recursive: true });

      // Preserve any pre-existing file we don't own so uninstall can restore it.
      if (
        (await exists(dest)) &&
        !ownedByOthers.has(move.to) &&
        !previousFiles.has(move.to)
      ) {
        const backup = backupPathFor(move.to);
        await fs.promises.mkdir(path.dirname(backup), { recursive: true });
        await fs.promises.copyFile(dest, backup);
        newBackups[move.to] = backup;
      }

      await fs.promises.copyFile(
        path.join(tempDir, ...move.from.split("/")),
        dest
      );
      written.push(move.to);
    }
  } catch (error) {
    throw new PartialInstallError(
      {
        fullName: step.fullName,
        version: previous?.version ?? step.version,
        files: [...new Set([...(previous?.files ?? []), ...written])],
        backups: { ...(previous?.backups ?? {}), ...newBackups },
        enabled: previous?.enabled ?? true,
        isDependency: previous ? previous.isDependency : step.isDependency,
        installedAt: previous?.installedAt ?? new Date().toISOString(),
      },
      error
    );
  }

  const writtenSet = new Set(written);
  if (previous) {
    // Remove files the new version no longer ships, restoring any original
    // game files they had replaced.
    await removeInstalledFiles(gameDir, {
      files: previous.files.filter((file) => !writtenSet.has(file)),
      backups: previous.backups,
    });
    // A disabled previous version leaves ".old" copies of files we replaced.
    for (const file of previous.files.filter((f) => writtenSet.has(f))) {
      await removeFileQuietly(
        path.join(gameDir, ...file.split("/")) + DISABLED_SUFFIX
      );
    }
  }

  const backups: Record<string, string> = {};
  for (const file of written) {
    const backup = newBackups[file] ?? previous?.backups[file];
    if (backup) backups[file] = backup;
  }

  return {
    fullName: step.fullName,
    version: step.version,
    files: written,
    backups,
    enabled: true,
    isDependency: previous
      ? previous.isDependency && step.isDependency
      : step.isDependency,
    installedAt: new Date().toISOString(),
  };
};

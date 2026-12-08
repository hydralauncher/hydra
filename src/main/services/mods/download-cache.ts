import { randomUUID } from "node:crypto";
import fs from "node:fs";

import { downloadToFile, removeFileQuietly } from "../download-to-file.js";
import { ModsError } from "./errors.js";

type Downloader = (
  url: string,
  dest: string,
  onProgress: (loaded: number, total: number | null) => void
) => Promise<unknown>;

export interface DownloadStep {
  fullName: string;
  downloadUrl: string;
  fileSize: number;
}

/**
 * Makes sure a complete copy of the package zip is cached. Downloads go to a
 * unique temporary file and are renamed only once complete, so a dropped
 * connection (or two games installing the same package at once) can never
 * leave a truncated zip that later installs would trust.
 */
export const ensureDownloaded = async (
  step: DownloadStep,
  zipPath: string,
  onProgress: (loaded: number, total: number | null) => void,
  download: Downloader = downloadToFile
) => {
  const expectedSize = step.fileSize > 0 ? step.fileSize : null;

  const isComplete = async () => {
    try {
      const { size } = await fs.promises.stat(zipPath);
      return size > 0 && (expectedSize === null || size === expectedSize);
    } catch {
      return false;
    }
  };

  if (await isComplete()) return;
  await removeFileQuietly(zipPath); // stale or truncated copy from an earlier run

  const partPath = `${zipPath}.${randomUUID()}.part`;
  try {
    await download(step.downloadUrl, partPath, onProgress);

    const { size } = await fs.promises.stat(partPath);
    if (size === 0 || (expectedSize !== null && size !== expectedSize)) {
      throw new ModsError("download_incomplete", { name: step.fullName });
    }

    await fs.promises.rename(partPath, zipPath);
  } finally {
    await removeFileQuietly(partPath); // no-op after a successful rename
  }
};

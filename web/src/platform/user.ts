import i18next from "i18next";
import type {
  DownloadSource,
  Theme,
  UpdateProfileRequest,
  UserPreferences,
  UserProfile,
} from "@types";
import { buildUserScreenshotPath } from "@shared";
import { setUsageAnalytics } from "@renderer/services/analytics";

import { HydraApi, WindowManager, logger } from "@main/services";
import {
  downloadSourcesSublevel,
  levelKeys,
  themesSublevel,
} from "@main/level";
import { ipc } from "./ipc";
import { leveldb } from "./level";
import { getPickedFile, releasePickedFile } from "./files";

/* Preferences */

export const getUserPreferences = async () =>
  ((await leveldb.get(levelKeys.userPreferences)) as UserPreferences | null) ??
  null;

export const updateUserPreferences = async (
  preferences: Partial<UserPreferences>
) => {
  // Before anything that could fail: off must stop at once.
  if (preferences.usageAnalytics !== undefined) {
    setUsageAnalytics(preferences.usageAnalytics);
  }

  const current = await getUserPreferences();
  const updated = { ...current, ...preferences } as UserPreferences;
  await leveldb.put(levelKeys.userPreferences, updated);

  if (preferences.language) {
    await leveldb.put(levelKeys.language, preferences.language, null, "utf8");
    if (HydraApi.isLoggedIn()) {
      HydraApi.patch("/profile", { language: preferences.language }).catch(
        () => undefined
      );
    }
  }

  ipc.send("on-user-preferences-updated", updated);
};

/* Profile */

const MAX_IMAGE_BYTES = {
  "profile-image": 10 * 1024 * 1024,
  "background-image": 20 * 1024 * 1024,
} as const;
const MAX_IMAGE_SIDE = 16_384;

/** The desktop app's checks, run on the cropped file before anything is sent. */
const checkImage = async (
  type: "profile-image" | "background-image",
  file: File
) => {
  if (file.size > MAX_IMAGE_BYTES[type]) throw new Error("image-too-large");
  const bitmap = await createImageBitmap(file).catch(() => null);
  if (!bitmap) throw new Error("image-unsupported");
  const tooLarge =
    bitmap.width > MAX_IMAGE_SIDE || bitmap.height > MAX_IMAGE_SIDE;
  bitmap.close();
  if (tooLarge) throw new Error("image-dimensions-too-large");
};

const uploadImage = async (
  type: "profile-image" | "background-image",
  path: string
) => {
  const file = getPickedFile(path);
  if (!file) throw new Error("image-not-found");
  await checkImage(type, file);
  const extension =
    file.name.split(".").pop()?.toLowerCase() ||
    file.type.split("/")[1] ||
    "png";
  const response = await HydraApi.post<{
    presignedUrl: string;
    profileImageUrl?: string;
    backgroundImageUrl?: string;
  }>(`/presigned-urls/${type}`, {
    imageExt: extension,
    imageLength: file.size,
  });
  // The presigned URL is on the storage host: plain fetch, no session cookie.
  const upload = await fetch(response.presignedUrl, {
    method: "PUT",
    body: file,
    headers: file.type ? { "Content-Type": file.type } : undefined,
  });
  if (!upload.ok) throw new Error(`image-upload-failed-${upload.status}`);
  releasePickedFile(path);
  return type === "background-image"
    ? response.backgroundImageUrl
    : response.profileImageUrl;
};

export const updateProfile = async (
  request: UpdateProfileRequest
): Promise<UserProfile> => {
  const { profileImageUrl, backgroundImageUrl, ...payload } = request;
  const body: Record<string, unknown> = { ...payload };

  if (profileImageUrl !== undefined) {
    body.profileImageUrl =
      profileImageUrl === null
        ? null
        : await uploadImage("profile-image", profileImageUrl);
  }
  if (backgroundImageUrl !== undefined) {
    body.backgroundImageUrl =
      backgroundImageUrl === null
        ? null
        : await uploadImage("background-image", backgroundImageUrl);
  }

  // The desktop app saves nothing when an image fails; the error reaches the form.
  if (
    (profileImageUrl && !body.profileImageUrl) ||
    (backgroundImageUrl && !body.backgroundImageUrl)
  ) {
    throw new Error("image-upload-failed-0");
  }

  const updated = await HydraApi.patch<UserProfile>("/profile", body);
  WindowManager.sendToAppWindows("on-profile-updated");
  return updated;
};

/* Themes */

export const themes = {
  add: (theme: Theme) => themesSublevel.put(theme.id, theme),
  getAll: () => themesSublevel.values().all(),
  deleteAll: () => themesSublevel.clear(),
  delete: (themeId: string) => themesSublevel.del(themeId),
  getById: async (themeId: string) =>
    (await themesSublevel.get(themeId)) ?? null,
  getActive: async () =>
    (await themesSublevel.values().all()).find((theme) => theme.isActive) ??
    null,
  toggle: async (themeId: string, isActive: boolean) => {
    const theme = await themesSublevel.get(themeId);
    if (!theme) throw new Error("Theme not found");
    await themesSublevel.put(themeId, {
      ...theme,
      isActive,
      updatedAt: new Date(),
    });
  },
  update: async (themeId: string, code: string) => {
    const theme = await themesSublevel.get(themeId);
    if (!theme) throw new Error("Theme not found");
    await themesSublevel.put(themeId, {
      ...theme,
      code,
      updatedAt: new Date(),
    });
    if (theme.isActive) ipc.broadcast("on-custom-theme-updated");
  },
};

/* Download sources */

/** Fired on `window` after a sync rewrites the stored sources. */
export const DOWNLOAD_SOURCES_UPDATED_EVENT = "hydra:download-sources-updated";

// Removals and sync writes run one at a time, so a sync can't restore a
// source removed while its request ran.
let downloadSourcesWrites: Promise<unknown> = Promise.resolve();

const writeDownloadSources = <T>(write: () => Promise<T>) => {
  const result = downloadSourcesWrites.then(write, write);
  downloadSourcesWrites = result.catch(() => undefined);
  return result;
};

export const downloadSources = {
  getAll: async () => {
    const sources = await downloadSourcesSublevel.values().all();
    return sources.sort(
      (a, b) =>
        new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime()
    );
  },

  add: async (url: string) => {
    const existing = await downloadSourcesSublevel.values().all();
    if (existing.some((source) => source.url === url)) {
      throw new Error("Download source with this URL already exists");
    }
    const source = await HydraApi.post<DownloadSource>(
      "/download-sources",
      { url },
      { needsAuth: false }
    );
    if (HydraApi.isLoggedIn() && HydraApi.hasActiveSubscription()) {
      await HydraApi.post("/profile/download-sources", { urls: [url] }).catch(
        (error) =>
          logger.error("Failed to add download source to profile", error)
      );
    }
    await downloadSourcesSublevel.put(source.id, {
      ...source,
      isRemote: true,
      createdAt: new Date().toISOString(),
    });
    return source;
  },

  remove: async (removeAll = false, downloadSourceId?: string) => {
    const params = new URLSearchParams({ all: removeAll.toString() });
    if (downloadSourceId) params.set("downloadSourceId", downloadSourceId);
    if (HydraApi.isLoggedIn() && HydraApi.hasActiveSubscription()) {
      void HydraApi.delete(`/profile/download-sources?${params}`).catch(
        () => undefined
      );
    }
    await writeDownloadSources(async () => {
      if (removeAll) await downloadSourcesSublevel.clear();
      else if (downloadSourceId)
        await downloadSourcesSublevel.del(downloadSourceId);
    });
  },

  sync: async () => {
    const sources = await downloadSourcesSublevel.values().all();
    if (!sources.length) return;
    const response = await HydraApi.post<DownloadSource[]>(
      "/download-sources/sync",
      { ids: sources.map((source) => source.id) },
      { needsAuth: false }
    );
    await writeDownloadSources(async () => {
      for (const source of response) {
        const current = await downloadSourcesSublevel.get(source.id);
        if (!current) continue;
        await downloadSourcesSublevel.put(source.id, { ...current, ...source });
      }
    });
    window.dispatchEvent(new Event(DOWNLOAD_SOURCES_UPDATED_EVENT));
  },

  /** Pulls the account's sources (Hydra Cloud) into this browser. */
  syncFromProfile: async () => {
    if (!HydraApi.isLoggedIn() || !HydraApi.hasActiveSubscription()) return;
    const remote = await HydraApi.get<DownloadSource[]>(
      "/profile/download-sources"
    ).catch(() => [] as DownloadSource[]);
    const existing = await downloadSourcesSublevel.values().all();
    const urls = new Set(existing.map((source) => source.url));
    for (const source of remote) {
      if (urls.has(source.url)) continue;
      await downloadSourcesSublevel.put(source.id, {
        ...source,
        isRemote: true,
        createdAt: new Date().toISOString(),
      });
    }
  },
};

/* Clipboard */

export const clipboard = {
  writeText: (text: string) => navigator.clipboard.writeText(text),

  writeImage: async (ownerId: string, screenshotId: string) => {
    try {
      const screenshot = await HydraApi.get<{ imageUrl?: string | null }>(
        buildUserScreenshotPath(ownerId, screenshotId),
        undefined,
        { needsAuth: HydraApi.isLoggedIn() }
      );
      if (!screenshot?.imageUrl) return false;
      const response = await fetch(screenshot.imageUrl);
      if (!response.ok) return false;
      const blob = await response.blob();
      // Clipboard images must be PNG in every browser.
      const png =
        blob.type === "image/png"
          ? blob
          : await new Promise<Blob | null>(async (resolve) => {
              const bitmap = await createImageBitmap(blob);
              const canvas = document.createElement("canvas");
              canvas.width = bitmap.width;
              canvas.height = bitmap.height;
              canvas.getContext("2d")?.drawImage(bitmap, 0, 0);
              bitmap.close();
              canvas.toBlob(resolve, "image/png");
            });
      if (!png) return false;
      await navigator.clipboard.write([
        new ClipboardItem({ "image/png": png }),
      ]);
      return true;
    } catch (error) {
      logger.error("Failed to copy screenshot", error);
      return false;
    }
  },
};

export const changeLanguage = (language: string) =>
  i18next.changeLanguage(language);

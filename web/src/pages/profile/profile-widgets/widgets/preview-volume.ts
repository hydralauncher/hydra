import { useSyncExternalStore } from "react";
import { logger } from "@renderer/logger";
import { applyVolume } from "./preview-audio";

const STORAGE_KEY = "profile-music-volume";
const DEFAULT_LEVEL = 0.7;

interface PreviewVolume {
  level: number;
  isMuted: boolean;
}

const readStored = (): PreviewVolume => {
  try {
    const stored = JSON.parse(
      localStorage.getItem(STORAGE_KEY) ?? "null"
    ) as Partial<PreviewVolume> | null;
    const level = stored?.level;
    if (typeof level === "number" && level > 0 && level <= 1) {
      return { level, isMuted: stored?.isMuted === true };
    }
  } catch {
    return { level: DEFAULT_LEVEL, isMuted: false };
  }
  return { level: DEFAULT_LEVEL, isMuted: false };
};

let volume = readStored();
const listeners = new Set<() => void>();

const change = (next: PreviewVolume) => {
  volume = next;
  applyVolume(currentVolume());
  for (const listener of listeners) listener();
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch (error) {
    logger.error(error);
  }
};

/** Squared, because hearing is closer to logarithmic than to linear. */
export const currentVolume = () => (volume.isMuted ? 0 : volume.level ** 2);

export const setVolume = (level: number) =>
  change(
    level > 0
      ? { level: Math.min(1, level), isMuted: false }
      : { level: volume.level, isMuted: true }
  );

export const toggleMute = () =>
  change({ level: volume.level, isMuted: !volume.isMuted });

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export const usePreviewVolume = () =>
  useSyncExternalStore(subscribe, () => volume);

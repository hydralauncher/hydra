import { useEffect } from "react";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";

const FRESH_MS = 60_000;

let updatedAt = performance.timeOrigin;

export function useOwnLibraryRefresh(isMe: boolean) {
  useEffect(() => {
    if (!isMe || Date.now() - updatedAt < FRESH_MS) return;
    updatedAt = Date.now();
    bridge.refreshLibraryAssets().catch((error) => {
      updatedAt = 0;
      logger.error("Failed to refresh the library", error);
    });
  }, [isMe]);
}

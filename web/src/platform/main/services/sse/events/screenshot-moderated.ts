import type { ScreenshotModerated } from "../types";
import { WindowManager } from "@main/services/window-manager";

// The desktop app updates its local upload queue here. The browser has no
// local uploads, so it only tells open screenshot views to refresh.
export const screenshotModeratedEvent = async (
  payload: ScreenshotModerated,
  signal: AbortSignal
) => {
  if (signal.aborted) return;
  WindowManager.sendToAppWindows("web:screenshot-moderated", payload);
};

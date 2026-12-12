import { FriendsSnapshotCache, WindowManager } from "@main/services";

const TOAST_TYPES = new Set(["success", "error", "warning"]);

export interface MainWindowToast {
  title: string;
  message?: string;
  type: "success" | "error" | "warning";
  duration?: number;
}

const isMainWindowToast = (value: unknown): value is MainWindowToast => {
  if (!value || typeof value !== "object") return false;
  const toast = value as Record<string, unknown>;
  return (
    typeof toast.title === "string" &&
    typeof toast.type === "string" &&
    TOAST_TYPES.has(toast.type) &&
    (toast.message === undefined || typeof toast.message === "string") &&
    (toast.duration === undefined || typeof toast.duration === "number")
  );
};

// Fired when the profile menu opens, so the list is usually cached by the time
// the user clicks "Friends".
export const prefetchFriends = async () => {
  void FriendsSnapshotCache.prefetch();
};

export const getFriendsSnapshot = () => FriendsSnapshotCache.get();

export const showToastInMainWindow = async (toast: unknown) => {
  if (!isMainWindowToast(toast)) return false;
  WindowManager.mainWindow.webContents.send("on-show-toast", toast);
  return true;
};

// Friend-request mutations go straight through the API, and the realtime push
// only reaches the other user, so the acting tab fans the change out itself.
export const syncFriendRequests = async (friendRequestCount: number) => {
  WindowManager.sendToAppWindows("on-sync-friend-requests", {
    friendRequestCount,
  });
};

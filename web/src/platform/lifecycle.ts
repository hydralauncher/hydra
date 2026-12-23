import { FriendsSnapshotCache, WindowManager, logger } from "@main/services";
import { SSEClient } from "@main/services/sse/sse-client";
import { ChatUnreadStore } from "@main/services/chat/chat-unread-store";
import { ChatOfficialMessages } from "@main/services/chat/chat-official-messages";
import { clearChatSenderProfiles } from "@main/services/chat/chat-sender-profiles";
import { ChatTaskbarBadge } from "@main/services/chat/chat-taskbar-badge";
import { closeChatNotifications } from "@main/services/notifications";

import { ipc } from "./ipc";
import { leveldb } from "./level";
import { syncLibrary } from "./library";
import { restoreSession, sessionEvents } from "./session";

const startSignedInServices = () => {
  SSEClient.close();
  SSEClient.connect();
  void syncLibrary().catch((error) =>
    logger.error("Failed to sync the library", error)
  );
};

const stopSignedInServices = () => {
  SSEClient.close();
  FriendsSnapshotCache.clear();
  ChatUnreadStore.clear();
  ChatOfficialMessages.stop();
  clearChatSenderProfiles();
  closeChatNotifications();
  ChatTaskbarBadge.clear();
  WindowManager.closeChatWindow();
  WindowManager.closeFriendsWindow();
};

/** Data from when the web app had download sources. */
const removeStoredDownloadSources = async () => {
  await leveldb.clear("downloadSources");
  await leveldb.del("downloadSourcesSinceValue");
  await leveldb.del("downloadSourcesCheckBaseline");
};

let started = false;

/**
 * Startup and account changes: restore the session, open the realtime socket,
 * and sync the library.
 */
export const startPlatform = async ({ background = false } = {}) => {
  if (started) return;
  started = true;

  sessionEvents.on("signIn", () => {
    startSignedInServices();
    ipc.send("on-signin");
  });
  sessionEvents.on("signOut", () => {
    stopSignedInServices();
    ipc.send("on-signout");
  });

  if (!background) {
    void removeStoredDownloadSources().catch((error) =>
      logger.error("Failed to remove the stored download sources", error)
    );
  }

  const user = await restoreSession();
  // Secondary tabs (the theme editor) skip the socket and the library sync.
  if (user && !background) startSignedInServices();
};

import i18next from "i18next";
import type {
  ChatAttachmentUploadProgress,
  ChatMessageRejectedSync,
  ChatMessageSync,
  ChatMessageVisibilitySync,
  ChatReactionSync,
  ChatTypingSync,
  ChatUnreadState,
  ChatWindowState,
  FriendPresenceSync,
  FriendRequestSync,
  LocalNotification,
  Notification,
  NotificationSync,
  OpenCheckoutOptions,
  Theme,
  UserFriend,
  UserPreferences,
} from "@types";
import {
  AuthPage,
  buildProfilePath,
  buildSettingsPath,
  buildThemeEditorPath,
  RETROACHIEVEMENTS_CONNECTION_PATH,
} from "@shared";

import { env, isStaging } from "./env";
import { ipc } from "./ipc";
import { hydraApi } from "./hydra-api";
import { leveldb } from "./level";
import {
  cropImage,
  getImageMetadata,
  pickImageFromUrl,
  pickRasterizedImage,
  showOpenDialog,
  type CropParams,
} from "./files";
import * as library from "./library";
import { getUnlockedAchievements } from "./achievements";
import * as catalogueExtras from "./catalogue-extras";
import { noLocalState } from "./no-local-state";
import { isUsageDataOff, track } from "@renderer/services/analytics";
import {
  clipboard,
  downloadSources,
  getUserPreferences,
  themes,
  updateProfile,
  updateUserPreferences,
} from "./user";
import { fetchMe, getCurrentUser, signOut, startSignIn } from "./session";
import {
  getGameAssets,
  getGameShopDetails,
  getGameStats,
} from "@main/events/catalogue";
import {
  getChatUnreadState,
  markChatRead,
  refreshOfficialChat,
  setChatWindowState,
} from "@main/events/chat/chat-state";
import { uploadChatAttachment } from "@main/events/chat/upload-chat-attachment";
import {
  getFriendsSnapshot,
  prefetchFriends,
  showToastInMainWindow,
  syncFriendRequests,
  type MainWindowToast,
} from "@main/events/friends";
import { LocalNotificationManager } from "@main/services/notifications";
import { WindowManager } from "@main/services/window-manager";

type Unsubscribe = () => void;

const listen =
  <Args extends unknown[]>(channel: string) =>
  (cb: (...args: Args) => void): Unsubscribe =>
    ipc.on(channel, cb as (...args: unknown[]) => void);

const appSessionId = crypto.randomUUID();

const navigate = (path: string) => ipc.send("on-navigate", path);

const openInNewTab = (url: string) => {
  window.open(url, "_blank", "noopener,noreferrer");
};

/** Every browser counts as "web": desktop-only branches compare against OS names. */
export type WebPlatform = "web" | "win32" | "linux" | "darwin";

/**
 * The app's platform API in the browser. Only features that work without the
 * desktop runtime are here.
 */
export const bridge = {
  ...noLocalState,

  /* Runtime */
  platform: "web" as WebPlatform,
  isWayland: false,
  // The browser draws the window frame, so the app hides its caption buttons.
  hasNativeWindowDecorations: true,
  getVersion: async () => env.version,
  isStaging: async () => isStaging,
  isPortableVersion: async () => false,
  getAppSessionId: async () => appSessionId,
  getCloudIframeUrl: async () => new URL("/cloud", env.checkoutUrl).toString(),

  /* API and storage */
  hydraApi,
  leveldb,

  /* Files and images */
  showOpenDialog,
  pickImageFromUrl,
  pickRasterizedImage,
  getProfileImageMetadata: getImageMetadata,
  processProfileImage: async (path: string) => ({
    imagePath: path,
    mimeType: (await getImageMetadata(path)).mimeType ?? "image/png",
  }),
  cropProfileImage: async (path: string, params: CropParams) => ({
    imagePath: await cropImage(path, params),
  }),
  // Images load straight from their URL; the desktop app resized them first.
  getProcessedImage: async (
    imageUrl: string | null,
    _options?: { width: number; height: number; preserveAnimation?: boolean }
  ) => imageUrl,
  getImageDataUrl: async (imageUrl: string) => imageUrl,
  clipboard,

  /* Shell */
  openExternal: async (url: string) => openInNewTab(url),
  openCheckout: async (options?: OpenCheckoutOptions) => {
    // The desktop app mints a one-off payment token from its refresh token.
    // A cookie session has no refresh token, so checkout signs in on its own.
    const url = new URL(env.checkoutUrl);
    if (options?.path?.startsWith("/")) url.pathname = options.path;
    if (options?.recipientId) {
      url.searchParams.set("recipientId", options.recipientId);
    }
    url.searchParams.set("lng", i18next.language);
    // The page has its own analytics.
    if (isUsageDataOff()) url.searchParams.set("analytics", "0");
    track("checkout_open");
    openInNewTab(url.toString());
  },

  /* Preferences */
  getUserPreferences,
  updateUserPreferences,
  onUserPreferencesUpdated: listen<[UserPreferences]>(
    "on-user-preferences-updated"
  ),
  autoLaunch: async () => undefined,

  /* Auth and profile */
  openAuthWindow: async (page: AuthPage) => {
    if (page === AuthPage.SignIn) {
      await startSignIn(page, i18next.language);
      return;
    }
    const url = new URL(`${env.authUrl}${page}`);
    url.searchParams.set("lng", i18next.language);
    openInNewTab(url.toString());
  },
  signOut,
  getMe: async () => (getCurrentUser() ? fetchMe().catch(() => null) : null),
  updateProfile,
  onSignIn: listen<[]>("on-signin"),
  onSignOut: listen<[]>("on-signout"),
  onAccountUpdated: listen<[]>("on-account-updated"),
  onProfileUpdated: listen<[]>("on-profile-updated"),

  /* RetroAchievements: the connection form opens in a popup tab */
  openRetroAchievementsConnectionWindow: async () => {
    window.open(
      `${location.origin}${RETROACHIEVEMENTS_CONNECTION_PATH}`,
      "hydra-retroachievements",
      "popup,width=480,height=640"
    );
  },
  completeRetroAchievementsConnectionWindow: async () => {
    ipc.broadcast("on-retroachievements-connected");
    window.close();
  },
  minimizeRetroAchievementsConnectionWindow: async () => window.close(),
  closeRetroAchievementsConnectionWindow: async () => window.close(),
  onRetroAchievementsConnected: listen<[]>("on-retroachievements-connected"),
  // Emulator accounts and local RetroAchievements caches are desktop state.
  linkRetroAchievementsEmulatorAccount: async (
    _username: string,
    _password: string
  ) => false,
  resetRetroAchievementsAchievements: async (_pendingSouvenirsOnly?: boolean) =>
    undefined,

  /* Catalogue */
  getGameShopDetails,
  getGameAssets,
  getGameStats,
  getUnlockedAchievements,
  getComparedUnlockedAchievements:
    catalogueExtras.getComparedUnlockedAchievements,
  deleteAchievementSouvenir: catalogueExtras.deleteAchievementSouvenir,
  getCatalogueNames: catalogueExtras.getCatalogueNames,
  getCoverPoster: catalogueExtras.getCoverPoster,
  getGameReviewPlaytime: catalogueExtras.getGameReviewPlaytime,

  /* Library */
  getLibrary: library.getLibrary,
  getHiddenLibrary: library.getHiddenLibrary,
  getGameByObjectId: library.getGameByObjectId,
  addGameToLibrary: library.addGameToLibrary,
  removeGameFromLibrary: library.removeGameFromLibrary,
  addGameToFavorites: library.addGameToFavorites,
  removeGameFromFavorites: library.removeGameFromFavorites,
  toggleGamePin: library.toggleGamePin,
  assignGameToCollection: library.assignGameToCollection,
  setGameVisibility: library.setGameVisibility,
  setCollectionGameOrder: catalogueExtras.setCollectionGameOrder,
  refreshLibraryAssets: () => library.syncLibrary(),
  getRemoteLibrarySyncState: library.isLibrarySyncing,
  onLibraryBatchComplete: listen<[]>("on-library-batch-complete"),
  onRemoteLibrarySyncStateChange: listen<[boolean]>(
    "on-remote-library-sync-state"
  ),

  /* Download sources */
  addDownloadSource: downloadSources.add,
  removeDownloadSource: downloadSources.remove,
  getDownloadSources: downloadSources.getAll,
  syncDownloadSources: downloadSources.sync,

  /* Notifications */
  getLocalNotifications: () => LocalNotificationManager.getNotifications(),
  getLocalNotificationsCount: () => LocalNotificationManager.getUnreadCount(),
  markLocalNotificationRead: (id: string) =>
    LocalNotificationManager.markAsRead(id),
  markLocalNotificationUnread: (id: string) =>
    LocalNotificationManager.markAsUnread(id),
  markAllLocalNotificationsRead: () => LocalNotificationManager.markAllAsRead(),
  deleteLocalNotification: (id: string) =>
    LocalNotificationManager.deleteNotification(id),
  clearAllLocalNotifications: () => LocalNotificationManager.clearAll(),
  onLocalNotificationCreated: listen<[LocalNotification]>(
    "on-local-notification-created"
  ),
  onSyncNotificationCount: listen<[NotificationSync]>(
    "on-sync-notification-count"
  ),
  onSyncFriendRequests: listen<[FriendRequestSync]>("on-sync-friend-requests"),
  syncFriendRequests,
  onLeaderboardNotification: listen<[Notification]>(
    "on-leaderboard-notification"
  ),
  onCloudGiftResolved: listen<[string]>("on-cloud-gift-resolved"),
  notifyCloudGiftResolved: async (giftId: string) => {
    ipc.send("on-cloud-gift-resolved", giftId);
  },

  /* Friends */
  openFriendsWindow: () => WindowManager.openFriendsWindow(),
  closeFriendsWindow: async () => WindowManager.closeFriendsWindow(),
  minimizeFriendsWindow: async () => WindowManager.closeFriendsWindow(),
  friendsWindowReady: async () => undefined,
  prefetchFriends,
  getFriendsSnapshot,
  openFriendProfileInMainWindow: async (userId: string) =>
    WindowManager.focusMainWindowAndNavigate(buildProfilePath(userId)),
  openAddFriendModalInMainWindow: async () =>
    WindowManager.openAddFriendModalInMainWindow(),
  showToastInMainWindow: (toast: MainWindowToast) =>
    showToastInMainWindow(toast),
  onShowToast: listen<[MainWindowToast]>("on-show-toast"),
  onOpenAddFriendModal: listen<[]>("on-open-add-friend-modal"),
  onFriendsUpdated: listen<[]>("on-friends-updated"),
  onFriendPresence: listen<[FriendPresenceSync]>("on-friend-presence"),
  onNavigate: listen<[string]>("on-navigate"),

  /* Chat */
  openChatWindow: (friend: UserFriend) => WindowManager.openChatWindow(friend),
  minimizeChatWindow: async () => WindowManager.closeChatWindow(),
  closeChatWindow: async () => WindowManager.closeChatWindow(),
  openGameInMainWindow: async (gamePath: string) => navigate(gamePath),
  openChatNotificationSettings: async () =>
    navigate(buildSettingsPath("notifications")),
  consumePendingChatFriends: async () =>
    WindowManager.consumePendingChatFriends(),
  onChatFriendsPending: listen<[]>("on-chat-friends-pending"),
  setChatWindowState: (state: ChatWindowState) => setChatWindowState(state),
  getChatUnreadState: (): Promise<ChatUnreadState> => getChatUnreadState(),
  markChatRead,
  refreshOfficialChat,
  uploadChatAttachment,
  onChatMessage: listen<[ChatMessageSync]>("on-chat-message"),
  onChatTyping: listen<[ChatTypingSync]>("on-chat-typing"),
  onChatReaction: listen<[ChatReactionSync]>("on-chat-reaction"),
  onChatMessageVisibility: listen<[ChatMessageVisibilitySync]>(
    "on-chat-message-visibility"
  ),
  onChatMessageRejected: listen<[ChatMessageRejectedSync]>(
    "on-chat-message-rejected"
  ),
  onChatAttachmentUploadProgress: listen<[ChatAttachmentUploadProgress]>(
    "on-chat-attachment-upload-progress"
  ),
  onChatMessageSound: listen<[]>("on-chat-message-sound"),
  onChatUnreadUpdated: listen<[ChatUnreadState]>("on-chat-unread-updated"),
  onChatResync: listen<[]>("on-chat-resync"),

  /* Themes */
  addCustomTheme: (theme: Theme) => themes.add(theme),
  getAllCustomThemes: () => themes.getAll(),
  deleteAllCustomThemes: () => themes.deleteAll(),
  deleteCustomTheme: (themeId: string) => themes.delete(themeId),
  updateCustomTheme: (themeId: string, code: string) =>
    themes.update(themeId, code),
  getCustomThemeById: (themeId: string) => themes.getById(themeId),
  getActiveCustomTheme: () => themes.getActive(),
  toggleCustomTheme: (themeId: string, isActive: boolean) =>
    themes.toggle(themeId, isActive),
  openEditorWindow: async (themeId: string) => {
    window.open(
      `${location.origin}${buildThemeEditorPath(themeId)}`,
      `hydra-theme-editor-${themeId}`,
      "popup,width=600,height=640"
    );
  },
  // The editor is its own tab: it closes itself, or is told to by another tab.
  closeEditorWindow: async (themeId?: string) => {
    if (location.pathname.startsWith("/theme-editor/")) {
      window.close();
      return;
    }
    ipc.broadcast("web:close-editor", themeId ?? null);
  },
  onCustomThemeUpdated: listen<[]>("on-custom-theme-updated"),
};

export type Bridge = typeof bridge;

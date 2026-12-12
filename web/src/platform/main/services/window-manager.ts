import type { ChatWindowState, UserFriend } from "@types";

import { ipc } from "../../ipc";

export type SocialPanel = "friends" | "chat";

const panelOpen: Record<SocialPanel, boolean> = { friends: false, chat: false };

const pageIsActive = () =>
  document.visibilityState === "visible" && document.hasFocus();

/**
 * The window manager of one browser tab: the friends and chat windows are
 * panels inside the page, and every "window" listens on `ipc`.
 */
export class WindowManager {
  private static chatWindowState: ChatWindowState = {
    activeFriendId: null,
    openFriendIds: [],
    openFriends: [],
  };

  private static pendingChatFriends: {
    friend: UserFriend;
    isBackground: boolean;
  }[] = [];

  static readonly mainWindow = {
    webContents: {
      send: (channel: string, ...args: unknown[]) => {
        ipc.send(channel, ...args);
      },
    },
  };

  static setPanelOpen(panel: SocialPanel, open: boolean) {
    panelOpen[panel] = open;
    ipc.send("web:panel-state", { ...panelOpen });
  }

  static isPanelOpen(panel: SocialPanel) {
    return panelOpen[panel];
  }

  static sendToAppWindows(channel: string, ...args: unknown[]) {
    ipc.send(channel, ...args);
  }

  static sendToChatWindow(channel: string, ...args: unknown[]) {
    ipc.send(channel, ...args);
  }

  static sendToFirstLoadedWindow(channel: string, ...args: unknown[]) {
    return ipc.send(channel, ...args);
  }

  static openFriendsWindow() {
    this.setPanelOpen("friends", true);
    return Promise.resolve();
  }

  static closeFriendsWindow() {
    this.setPanelOpen("friends", false);
  }

  static openChatWindow(
    friend: UserFriend,
    { activate = true, isBackground = !activate } = {}
  ) {
    this.pendingChatFriends.push({ friend, isBackground });
    if (activate) this.setPanelOpen("chat", true);
    ipc.send("on-chat-friends-pending");
    return Promise.resolve();
  }

  static closeChatWindow() {
    this.setPanelOpen("chat", false);
  }

  static showIncomingChatMessage(friend: UserFriend) {
    if (!panelOpen.chat) return;
    if (!this.chatWindowState.openFriendIds.includes(friend.id)) {
      this.pendingChatFriends.push({ friend, isBackground: true });
      ipc.send("on-chat-friends-pending");
    }
  }

  static consumePendingChatFriends() {
    const friends = this.pendingChatFriends;
    this.pendingChatFriends = [];
    return friends;
  }

  static setChatWindowState(state: ChatWindowState) {
    this.chatWindowState = state;
  }

  static isMainWindowFocused() {
    return pageIsActive();
  }

  /** Whether a chat window is on screen (not minimized) in a focused page. */
  static isChatWindowFocused() {
    return (
      panelOpen.chat &&
      this.chatWindowState.openFriendIds.length > 0 &&
      pageIsActive()
    );
  }

  /** Several chat windows can be on screen at once; any of them counts. */
  static isChatConversationVisible(friendId: string) {
    return (
      this.isChatWindowFocused() &&
      this.chatWindowState.openFriendIds.includes(friendId)
    );
  }

  static isChatConversationOpenInFocusedWindow(friendId: string) {
    return (
      this.isChatWindowFocused() &&
      this.chatWindowState.openFriendIds.includes(friendId)
    );
  }

  static focusMainWindowAndNavigate(path: string) {
    window.focus();
    ipc.send("on-navigate", path);
  }

  static openAddFriendModalInMainWindow() {
    window.focus();
    ipc.send("on-open-add-friend-modal");
  }
}

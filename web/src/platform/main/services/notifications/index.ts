import { t } from "i18next";
import type { UserPreferences, UserProfile } from "@types";

import { db, levelKeys } from "@main/level";
import { WindowManager } from "../window-manager";

export { LocalNotificationManager } from "./local-notifications";

const APP_ICON = "/icon.png";
const CHAT_NOTIFICATION_BODY_MAX_LENGTH = 200;
const CHAT_UNREAD_SUMMARY_NOTIFICATION_KEY = "unread-summary";

const canNotify = () =>
  typeof Notification !== "undefined" && Notification.permission === "granted";

/** Asks once, from a user gesture, for permission to show system notifications. */
export const requestNotificationPermission = async () => {
  if (typeof Notification === "undefined") return "denied" as const;
  if (Notification.permission !== "default") return Notification.permission;
  return Notification.requestPermission();
};

const show = (
  title: string,
  options: NotificationOptions & { tag?: string },
  onClick?: () => void
) => {
  if (!canNotify()) return null;
  const notification = new Notification(title, {
    icon: APP_ICON,
    ...options,
  });
  notification.onclick = () => {
    window.focus();
    onClick?.();
    notification.close();
  };
  return notification;
};

export const publishLeaderboardNotification = async (
  content: { title: string; body: string; imageUrl: string | null },
  onClick: () => void,
  signal?: AbortSignal
) => {
  if (signal?.aborted) return;
  show(
    content.title,
    { body: content.body, icon: content.imageUrl ?? APP_ICON },
    onClick
  );
};

export const publishNewFriendRequestNotification = async (
  user: UserProfile,
  signal?: AbortSignal
) => {
  if (signal?.aborted) return;
  const userPreferences = (await db.get(levelKeys.userPreferences)) as
    UserPreferences | undefined;
  if (signal?.aborted) return;
  if (!userPreferences?.friendRequestNotificationsEnabled) return;

  show(t("new_friend_request_title", { ns: "notifications" }), {
    body: t("new_friend_request_description", {
      ns: "notifications",
      displayName: user.displayName,
    }),
    icon: user.profileImageUrl ?? APP_ICON,
  });
};

export const publishFriendStartedPlayingGameNotification = async (
  friend: {
    displayName: string;
    profileImageUrl: string | null;
    gameTitle: string | null;
  },
  signal?: AbortSignal
) => {
  if (signal?.aborted) return;
  show(
    t("friend_started_playing_game", {
      ns: "notifications",
      displayName: friend.displayName,
    }),
    {
      body: friend.gameTitle ?? undefined,
      icon: friend.profileImageUrl ?? APP_ICON,
    }
  );
};

const chatNotifications = new Map<string, Notification>();
// Bumped on sign-out, so a notification from an earlier session never opens a
// chat for the wrong account.
let chatNotificationSession = 0;

export const closeChatNotifications = () => {
  chatNotificationSession++;
  const notifications = [...chatNotifications.values()];
  chatNotifications.clear();
  for (const notification of notifications) notification.close();
};

const playChatMessageSound = () => {
  WindowManager.sendToFirstLoadedWindow("on-chat-message-sound");
};

const showChatNotification = async (
  key: string,
  content: { title: string; body: string; imageUrl: string | null },
  onClick: () => void,
  signal?: AbortSignal
) => {
  if (signal?.aborted) return;
  const session = chatNotificationSession;

  chatNotifications.get(key)?.close();
  const notification = show(
    content.title,
    {
      body:
        content.body.length > CHAT_NOTIFICATION_BODY_MAX_LENGTH
          ? `${content.body.slice(0, CHAT_NOTIFICATION_BODY_MAX_LENGTH)}…`
          : content.body,
      icon: content.imageUrl ?? APP_ICON,
      silent: true,
      tag: `chat-${key}`,
    },
    () => {
      if (session === chatNotificationSession) onClick();
    }
  );
  if (notification) {
    notification.onclose = () => {
      if (chatNotifications.get(key) === notification) {
        chatNotifications.delete(key);
      }
    };
    chatNotifications.set(key, notification);
  }

  if (!WindowManager.isChatWindowFocused()) playChatMessageSound();
};

type ChatSender = Pick<UserProfile, "id" | "displayName" | "profileImageUrl">;

export const publishChatMessageNotification = (
  sender: ChatSender,
  body: string,
  onClick: () => void,
  signal?: AbortSignal
) =>
  showChatNotification(
    sender.id,
    {
      title: t("chat_message_title", {
        ns: "notifications",
        displayName: sender.displayName,
      }),
      body,
      imageUrl: sender.profileImageUrl,
    },
    onClick,
    signal
  );

export const publishChatUnreadNotification = (
  unread:
    | { kind: "friend"; sender: ChatSender; messageCount: number }
    | { kind: "summary"; friendCount: number; messageCount: number },
  onClick: () => void,
  signal?: AbortSignal
) =>
  unread.kind === "friend"
    ? showChatNotification(
        unread.sender.id,
        {
          title: t("chat_message_title", {
            ns: "notifications",
            displayName: unread.sender.displayName,
          }),
          body: t("chat_unread_from_friend", {
            ns: "notifications",
            count: unread.messageCount,
          }),
          imageUrl: unread.sender.profileImageUrl,
        },
        onClick,
        signal
      )
    : showChatNotification(
        CHAT_UNREAD_SUMMARY_NOTIFICATION_KEY,
        {
          title: t("chat_unread_summary_title", {
            ns: "notifications",
            count: unread.messageCount,
          }),
          body: t("chat_unread_summary_body", {
            ns: "notifications",
            count: unread.friendCount,
          }),
          imageUrl: null,
        },
        onClick,
        signal
      );

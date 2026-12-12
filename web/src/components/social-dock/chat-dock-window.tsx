import { useTranslation } from "react-i18next";
import { ArrowLeftIcon, DashIcon, XIcon } from "@primer/octicons-react";
import cn from "classnames";

import type { ChatConversation } from "@renderer/pages/chat-window/chat-types";
import {
  ChatFriendAvatar,
  ChatFriendStatus,
} from "@renderer/pages/chat-window/chat-friend-status";
import { ChatOfficialBadge } from "@renderer/pages/chat-window/chat-official-badge";
import { isOfficialAccount } from "@renderer/pages/chat-window/chat-sidebar-layout";

import { bridge } from "@renderer/platform";

const MAX_BADGE_COUNT = 99;

export interface ChatDockWindowProps {
  conversation: ChatConversation;
  isMinimized: boolean;
  isFocused: boolean;
  /** Phones show one window over the whole screen, with a back button. */
  isPhone: boolean;
  onFocus: () => void;
  onToggleMinimized: () => void;
  onClose: () => void;
  /** The conversation itself, rendered only while the window is open. */
  children: React.ReactNode;
}

/**
 * One conversation docked at the bottom of the page: a small window with the
 * friend in its title bar, or a tab while minimized.
 */
export function ChatDockWindow({
  conversation,
  isMinimized,
  isFocused,
  isPhone,
  onFocus,
  onToggleMinimized,
  onClose,
  children,
}: Readonly<ChatDockWindowProps>) {
  const { t } = useTranslation("friends_window");
  const { t: tChat } = useTranslation("chat_window");
  const { friend, isTyping, unreadCount } = conversation;
  const isOfficial = isOfficialAccount(friend);
  const name = friend.displayName;

  const closeButton = (
    <button
      data-track="chat_close"
      type="button"
      className="chat-dock__control"
      onClick={onClose}
      aria-label={t("close_chat_with", { name })}
      title={t("close")}
    >
      <XIcon size={16} />
    </button>
  );

  if (isMinimized) {
    const label =
      unreadCount > 0
        ? `${t("open_chat_with", { name })}, ${t("unread_messages", {
            count: unreadCount,
          })}`
        : t("open_chat_with", { name });

    return (
      <div className="chat-dock__tab" data-friend-id={friend.id}>
        <button
          data-track="chat_open"
          type="button"
          className="chat-dock__tab-main"
          onClick={onToggleMinimized}
          aria-label={label}
        >
          <ChatFriendAvatar friend={friend} size={24} />
          <span className="chat-dock__tab-name">{name}</span>
          {unreadCount > 0 && (
            <span className="chat-dock__count" aria-hidden="true">
              {unreadCount > MAX_BADGE_COUNT
                ? `${MAX_BADGE_COUNT}+`
                : unreadCount}
            </span>
          )}
        </button>
        {closeButton}
      </div>
    );
  }

  const identity = (
    <>
      <ChatFriendAvatar friend={friend} size={32} />
      <span className="chat-dock__identity-text">
        <span className="chat-dock__name">
          <span className="chat-dock__name-text">{name}</span>
          {isOfficial && <ChatOfficialBadge size={14} />}
        </span>
        {isOfficial ? (
          <span className="chat-window__friend-status">
            {tChat("official_subtitle")}
          </span>
        ) : (
          <ChatFriendStatus friend={friend} isTyping={isTyping} />
        )}
      </span>
    </>
  );

  return (
    <section
      className={cn("chat-window", "chat-dock__window", {
        "chat-dock__window--focused": isFocused,
      })}
      aria-label={t("chat_with", { name })}
      data-friend-id={friend.id}
      onFocusCapture={onFocus}
      onPointerDownCapture={onFocus}
    >
      <header className="chat-dock__header">
        {isPhone && (
          <button
            type="button"
            className="chat-dock__control"
            onClick={onClose}
            aria-label={t("back_to_friends")}
            title={t("back_to_friends")}
          >
            <ArrowLeftIcon size={18} />
          </button>
        )}

        {isOfficial ? (
          <span className="chat-dock__identity">{identity}</span>
        ) : (
          <button
            data-track="friend_profile"
            type="button"
            className="chat-dock__identity"
            onClick={() => void bridge.openFriendProfileInMainWindow(friend.id)}
            aria-label={tChat("view_profile_of", { name })}
            title={tChat("view_profile")}
          >
            {identity}
          </button>
        )}

        {!isPhone && (
          <button
            type="button"
            className="chat-dock__control"
            onClick={onToggleMinimized}
            aria-label={t("minimize_chat_with", { name })}
            title={t("minimize")}
          >
            <DashIcon size={16} />
          </button>
        )}
        {!isPhone && closeButton}
      </header>

      {children}
    </section>
  );
}

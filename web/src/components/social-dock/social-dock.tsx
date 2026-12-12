import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";

import { ConfirmationModal } from "@renderer/components";
import {
  PHONE_LAYOUT_QUERY,
  SIDEBAR_RAIL_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { useFeature } from "@renderer/hooks/use-feature";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import type { UserFriend } from "@types";
import { ChatConversationView } from "@renderer/pages/chat-window/chat-conversation";
import { playMessageSound } from "@renderer/pages/chat-window/chat-sounds";
import type { ChatConversation } from "@renderer/pages/chat-window/chat-types";
import { useChat } from "@renderer/pages/chat-window/use-chat";
import { WindowManager } from "@renderer/platform/main/services/window-manager";
import { ipc } from "@renderer/platform/ipc";

import { ChatDockWindow } from "./chat-dock-window";
import { FriendsDock } from "./friends-dock";
import { useChatConversations } from "./use-chat-conversations";
import { useFriendsData } from "./use-friends-data";

import "@renderer/pages/chat-window/chat-window.scss";
import "./social-dock.scss";

import { bridge } from "@renderer/platform";

type PanelState = { friends: boolean; chat: boolean };

interface DockWindow {
  friendId: string;
  isMinimized: boolean;
}

// Keep in step with social-dock.scss.
const LIST_WIDTH = 280;
const RAIL_WIDTH = 64;
const WINDOW_WIDTH = 328;
const WINDOW_GAP = 12;
const MAX_OPEN_WINDOWS = 3;

/** Minimizes open windows past `max`, oldest first. Same array if none. */
const capOpenWindows = (windows: DockWindow[], max: number) => {
  let open = 0;
  let changed = false;
  const next = windows.map((dockWindow) => {
    if (dockWindow.isMinimized) return dockWindow;
    open += 1;
    if (open <= max) return dockWindow;
    changed = true;
    return { ...dockWindow, isMinimized: true };
  });
  return changed ? next : windows;
};

function useViewportWidth() {
  const [width, setWidth] = useState(() => window.innerWidth);

  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  return width;
}

/**
 * The friends list, docked at the page's right edge, and the chat windows
 * docked along the bottom. It mounts the first time either opens and stays
 * mounted, so drafts and loaded history survive closing them.
 */
export function SocialDock() {
  const { userDetails } = useUserDetails();
  const [panels, setPanels] = useState<PanelState>({
    friends: WindowManager.isPanelOpen("friends"),
    chat: WindowManager.isPanelOpen("chat"),
  });
  const [isMounted, setIsMounted] = useState(panels.friends || panels.chat);

  useEffect(
    () =>
      ipc.on("web:panel-state", (state: PanelState) => {
        setPanels(state);
        if (state.friends || state.chat) setIsMounted(true);
      }),
    []
  );

  if (!userDetails || !isMounted) return null;

  return <SocialDockContent listOpen={panels.friends} chatOpen={panels.chat} />;
}

interface SocialDockContentProps {
  listOpen: boolean;
  chatOpen: boolean;
}

function SocialDockContent({
  listOpen,
  chatOpen,
}: Readonly<SocialDockContentProps>) {
  const { t: tProfile } = useTranslation("user_profile");
  const { isFeatureEnabled, Feature } = useFeature();
  const { undoFriendship, blockUser } = useUserDetails();
  const { showSuccessToast, showErrorToast } = useToast();

  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const isRail = useMediaQuery(SIDEBAR_RAIL_QUERY) && !isPhone;
  const viewportWidth = useViewportWidth();

  const friendsData = useFriendsData();
  const { friends, chatUnread, fetchFriends } = friendsData;
  const {
    conversations,
    updateConversation,
    ensureConversation,
    loadConversations,
  } = useChatConversations(friends);

  const [windows, setWindows] = useState<DockWindow[]>([]);
  const [focusedId, setFocusedId] = useState<string | null>(null);

  const listWidth = listOpen ? (isRail ? RAIL_WIDTH : LIST_WIDTH) : 0;
  const maxOpenWindows = isPhone
    ? 1
    : Math.max(
        1,
        Math.min(
          MAX_OPEN_WINDOWS,
          Math.floor(
            (viewportWidth - listWidth - WINDOW_GAP) /
              (WINDOW_WIDTH + WINDOW_GAP)
          )
        )
      );

  useEffect(() => {
    setWindows((current) => capOpenWindows(current, maxOpenWindows));
  }, [maxOpenWindows]);

  const conversationsRef = useRef(conversations);
  const chatUnreadRef = useRef(chatUnread);
  useEffect(() => {
    conversationsRef.current = conversations;
    chatUnreadRef.current = chatUnread;
  }, [conversations, chatUnread]);

  const openWindow = useCallback(
    (friend: UserFriend, { isBackground = false } = {}) => {
      ensureConversation(friend);

      if (isBackground) {
        // A window that opens itself for a message starts with its badge.
        updateConversation(friend.id, (conversation) =>
          conversation.loadState === "idle"
            ? {
                ...conversation,
                unreadCount: Math.max(
                  conversation.unreadCount,
                  chatUnreadRef.current.byFriend[friend.id] ?? 1
                ),
              }
            : conversation
        );
        setWindows((current) =>
          current.some((dockWindow) => dockWindow.friendId === friend.id)
            ? current
            : [...current, { friendId: friend.id, isMinimized: true }]
        );
        return;
      }

      setWindows((current) =>
        capOpenWindows(
          [
            { friendId: friend.id, isMinimized: false },
            ...current.filter(
              (dockWindow) => dockWindow.friendId !== friend.id
            ),
          ],
          maxOpenWindows
        )
      );
      setFocusedId(friend.id);
    },
    [ensureConversation, updateConversation, maxOpenWindows]
  );

  const closeWindow = useCallback((friendId: string) => {
    setWindows((current) =>
      current.filter((dockWindow) => dockWindow.friendId !== friendId)
    );
    setFocusedId((current) => (current === friendId ? null : current));
  }, []);

  const toggleMinimized = useCallback(
    (friendId: string) => {
      const dockWindow = windows.find(
        (current) => current.friendId === friendId
      );
      if (!dockWindow) return;

      if (dockWindow.isMinimized) {
        const conversation = conversationsRef.current.find(
          (current) => current.friend.id === friendId
        );
        if (conversation) openWindow(conversation.friend);
        return;
      }

      setWindows((current) =>
        current.map((other) =>
          other.friendId === friendId ? { ...other, isMinimized: true } : other
        )
      );
      setFocusedId((current) => (current === friendId ? null : current));
    },
    [windows, openWindow]
  );

  // Windows asked for elsewhere (a profile, a notification, a new message
  // while chats are open) wait in WindowManager until picked up here.
  useEffect(() => {
    const openPending = async () => {
      const pending = await bridge.consumePendingChatFriends();
      for (const { friend, isBackground } of pending) {
        openWindow(friend, { isBackground });
      }
    };

    void openPending();
    return bridge.onChatFriendsPending(() => void openPending());
  }, [openWindow]);

  // WindowManager's "chat" panel means "some chat window exists".
  const windowCountRef = useRef(0);
  useEffect(() => {
    const count = windows.length;
    const previous = windowCountRef.current;
    windowCountRef.current = count;

    if (count > 0 && !WindowManager.isPanelOpen("chat")) {
      WindowManager.setPanelOpen("chat", true);
    } else if (
      count === 0 &&
      previous > 0 &&
      WindowManager.isPanelOpen("chat")
    ) {
      WindowManager.setPanelOpen("chat", false);
    }
  }, [windows.length]);

  // Closing the chat panel from outside (signing out) closes every window.
  useEffect(() => {
    if (!chatOpen) {
      setWindows((current) => (current.length > 0 ? [] : current));
      setFocusedId(null);
    }
  }, [chatOpen]);

  // A message from someone the list doesn't know yet means a new
  // conversation: refresh the list to show it.
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    const unsubscribe = bridge.onChatMessage(({ friendId }) => {
      const isKnown = conversationsRef.current.some(
        (conversation) => conversation.friend.id === friendId
      );
      if (isKnown || timer) return;
      timer = setTimeout(() => {
        timer = null;
        void loadConversations();
      }, 300);
    });

    return () => {
      unsubscribe();
      if (timer) clearTimeout(timer);
    };
  }, [loadConversations]);

  // The main process decides when a message is worth a sound; this plays it.
  useEffect(
    () =>
      bridge.onChatMessageSound(() => {
        void playMessageSound();
      }),
    []
  );

  const openWindows = windows.filter((dockWindow) => !dockWindow.isMinimized);
  const focusedOpenId =
    focusedId &&
    openWindows.some((dockWindow) => dockWindow.friendId === focusedId)
      ? focusedId
      : (openWindows[0]?.friendId ?? null);
  const visibleIds = isPhone
    ? focusedOpenId
      ? [focusedOpenId]
      : []
    : openWindows.map((dockWindow) => dockWindow.friendId);

  const chat = useChat({
    conversations,
    visibleIds,
    focusedId: focusedOpenId,
    updateConversation,
  });

  // Images that finish preparing after their window closed are freed.
  const preparingImagesRef = useRef(new Map<string, number>());
  const windowIds = useMemo(
    () => new Set(windows.map((dockWindow) => dockWindow.friendId)),
    [windows]
  );
  const windowIdsRef = useRef(windowIds);
  windowIdsRef.current = windowIds;

  // Esc in a chat window's composer closes that window, unless the
  // composer used it (to cancel a reply).
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (document.querySelector("[data-hydra-dialog]")) return;

      const target = event.target as HTMLElement | null;
      if (!target?.classList.contains("chat-window__composer-input")) return;
      const friendId = target
        .closest<HTMLElement>(".chat-dock__window")
        ?.getAttribute("data-friend-id");
      if (friendId) closeWindow(friendId);
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [closeWindow]);

  const [confirmation, setConfirmation] = useState<{
    kind: "undo" | "block";
    friend: UserFriend;
  } | null>(null);
  const [isConfirming, setIsConfirming] = useState(false);

  const confirmAction = async () => {
    if (!confirmation) return;
    const { kind, friend } = confirmation;

    setIsConfirming(true);
    try {
      if (kind === "undo") {
        await undoFriendship(friend.id);
        showSuccessToast(tProfile("friendship_removed"));
      } else {
        await blockUser(friend.id);
        closeWindow(friend.id);
        showSuccessToast(tProfile("user_blocked_successfully"));
      }
      void fetchFriends();
      void loadConversations();
    } catch (error) {
      logger.error(
        kind === "undo" ? "Failed to remove friend" : "Failed to block user",
        error
      );
      showErrorToast(tProfile("try_again"));
    } finally {
      setIsConfirming(false);
      setConfirmation(null);
    }
  };

  const renderConversation = (conversation: ChatConversation) => {
    const friendId = conversation.friend.id;

    return (
      <ChatConversationView
        key={friendId}
        conversation={conversation}
        imagesEnabled={isFeatureEnabled(Feature.ChatImages)}
        sendCooldown={chat.sendCooldown}
        sendRejections={chat.sendRejections}
        onDraftChange={(draft) => {
          updateConversation(friendId, (current) => ({ ...current, draft }));
          chat.notifyTyping(friendId, draft);
        }}
        onDraftImagesChange={(update) => {
          if (!windowIdsRef.current.has(friendId)) {
            for (const image of update([])) URL.revokeObjectURL(image.url);
            return;
          }
          updateConversation(friendId, (current) => ({
            ...current,
            draftImages: update(current.draftImages),
          }));
        }}
        onPreparingImagesChange={(count) => {
          if (count > 0) preparingImagesRef.current.set(friendId, count);
          else preparingImagesRef.current.delete(friendId);
        }}
        onReplyChange={(replyToSeq) =>
          updateConversation(friendId, (current) => ({
            ...current,
            replyToSeq,
          }))
        }
        onSend={(text) => chat.send(friendId, text)}
        onReact={(seq, emoji) => void chat.react(friendId, seq, emoji)}
        reactionError={
          chat.reactionError?.friendId === friendId
            ? chat.reactionError.kind
            : null
        }
        onRetry={(clientNonce) => chat.retry(friendId, clientNonce)}
        onRemove={(clientNonce) => chat.remove(friendId, clientNonce)}
        onLoadOlder={() => chat.loadOlder(friendId)}
        onLoadThrough={(seq) => chat.loadThrough(friendId, seq)}
        onReload={() => chat.loadLatest(friendId)}
      />
    );
  };

  return (
    <>
      {listOpen && (
        <FriendsDock
          friends={friends}
          isLoading={friendsData.isLoading}
          conversations={conversations}
          chatUnread={chatUnread}
          friendRequests={friendsData.friendRequests}
          windowIds={windowIds}
          isRail={isRail}
          onAcceptRequest={(userId) => void friendsData.acceptRequest(userId)}
          onRefuseRequest={(userId) => void friendsData.refuseRequest(userId)}
          onOpenChat={(friend) => openWindow(friend)}
          onUndoFriendship={(friend) =>
            setConfirmation({ kind: "undo", friend })
          }
          onBlock={(friend) => setConfirmation({ kind: "block", friend })}
          onHide={() => WindowManager.closeFriendsWindow()}
        />
      )}

      {windows.length > 0 && (
        <div
          className={cn("chat-dock", {
            "chat-dock--phone": isPhone,
          })}
          style={
            { "--chat-dock-offset": `${listWidth}px` } as React.CSSProperties
          }
        >
          {windows.map((dockWindow) => {
            const conversation = conversations.find(
              (current) => current.friend.id === dockWindow.friendId
            );
            if (!conversation) return null;

            const isShown =
              !dockWindow.isMinimized &&
              (!isPhone || dockWindow.friendId === focusedOpenId);

            return (
              <ChatDockWindow
                key={dockWindow.friendId}
                conversation={conversation}
                isMinimized={!isShown}
                isFocused={dockWindow.friendId === focusedOpenId}
                isPhone={isPhone}
                onFocus={() => setFocusedId(dockWindow.friendId)}
                onToggleMinimized={() => toggleMinimized(dockWindow.friendId)}
                onClose={() => closeWindow(dockWindow.friendId)}
              >
                {isShown && renderConversation(conversation)}
              </ChatDockWindow>
            );
          })}
        </div>
      )}

      <ConfirmationModal
        visible={confirmation !== null}
        title={
          confirmation?.kind === "block"
            ? tProfile("block_user")
            : tProfile("undo_friendship")
        }
        descriptionText={
          confirmation?.kind === "block"
            ? tProfile("user_block_modal_text", {
                displayName: confirmation.friend.displayName,
              })
            : tProfile("undo_friendship_modal_text", {
                displayName: confirmation?.friend.displayName ?? "",
              })
        }
        confirmButtonLabel={
          confirmation?.kind === "block"
            ? tProfile("block_user")
            : tProfile("undo_friendship")
        }
        cancelButtonLabel={tProfile("cancel")}
        buttonsIsDisabled={isConfirming}
        onConfirm={() => void confirmAction()}
        onClose={() => setConfirmation(null)}
      />
    </>
  );
}

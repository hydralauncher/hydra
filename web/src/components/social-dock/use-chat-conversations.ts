import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { OFFICIAL_MESSAGES_PATH } from "@shared";
import type { ChatConversationsPage, UserFriend } from "@types";
import {
  applyOfficialPage,
  isOfficialMessagesPage,
} from "@renderer/pages/chat-window/chat-official";
import {
  isOfficialAccount,
  toConversationLastMessage,
} from "@renderer/pages/chat-window/chat-sidebar-layout";
import type { ChatConversation } from "@renderer/pages/chat-window/chat-types";

import { bridge } from "@renderer/platform";

const CHAT_CONVERSATIONS_PATH = "/profile/chats";
/** Largest page the API serves. */
const CHAT_CONVERSATIONS_PAGE_SIZE = 50;
/** Older conversations stay reachable from the friend's row. */
const CHAT_CONVERSATIONS_LIMIT = 200;

export const createConversation = (friend: UserFriend): ChatConversation => ({
  friend,
  messages: [],
  isTyping: false,
  unreadCount: 0,
  draft: "",
  draftImages: [],
  replyToSeq: null,
  canSend: true,
  loadState: "idle",
  hasMoreBefore: false,
  isLoadingOlder: false,
  gapAfterSeq: null,
});

/**
 * Every conversation the user has, from the conversations endpoint, plus the
 * official one. Ones opened in a window keep their loaded history; the rest
 * carry their latest message and unread count from the list until opened.
 * Presence and games come from `friends`, the friends list.
 */
export function useChatConversations(friends: UserFriend[]) {
  const { i18n } = useTranslation("chat_window");
  const [conversations, setConversations] = useState<ChatConversation[]>([]);

  const listRequestIdRef = useRef(0);

  const loadConversations = useCallback(async () => {
    const requestId = ++listRequestIdRef.current;
    const listed: ChatConversationsPage["conversations"] = [];
    let cursor: string | null = null;

    try {
      do {
        const page: ChatConversationsPage =
          await bridge.hydraApi.get<ChatConversationsPage>(
            CHAT_CONVERSATIONS_PATH,
            {
              params: {
                take: CHAT_CONVERSATIONS_PAGE_SIZE,
                ...(cursor ? { cursor } : {}),
              },
            }
          );
        listed.push(...page.conversations);
        cursor = page.nextCursor;
      } while (cursor && listed.length < CHAT_CONVERSATIONS_LIMIT);
    } catch {
      // The list keeps what it has; the next resync retries.
      return;
    }
    if (requestId !== listRequestIdRef.current) return;

    setConversations((current) => {
      const knownIds = new Set(
        current.map((conversation) => conversation.friend.id)
      );
      const listedById = new Map(listed.map((dto) => [dto.friendId, dto]));

      const known = current.map((conversation) => {
        const dto = listedById.get(conversation.friend.id);
        return dto
          ? {
              ...conversation,
              // An open built from a notification may lack the mark.
              friend: { ...conversation.friend, ...dto.friend },
              lastMessage: toConversationLastMessage(dto),
              // A conversation that never loaded counts from the list.
              unreadCount:
                conversation.loadState === "idle"
                  ? dto.unreadCount
                  : conversation.unreadCount,
              canSend: dto.canSend && !isOfficialAccount(dto.friend),
            }
          : conversation;
      });

      const rest = listed
        .filter((dto) => !knownIds.has(dto.friendId))
        .map((dto) => ({
          ...createConversation({
            ...dto.friend,
            currentGame: null,
            backgroundImageUrl: null,
            isOnline: false,
          }),
          lastMessage: toConversationLastMessage(dto),
          unreadCount: dto.unreadCount,
          // One way, whatever the API says about the relationship.
          canSend: dto.canSend && !isOfficialAccount(dto.friend),
        }));

      return [...known, ...rest];
    });
  }, []);

  const officialRequestIdRef = useRef(0);
  const officialRevisionRef = useRef<number | null>(null);
  const language = i18n.language;
  const languageRef = useRef(language);

  // Official messages aren't part of the list above: older launchers read
  // that too, and they would show this as a direct conversation.
  const loadOfficialConversation = useCallback(async () => {
    const requestId = ++officialRequestIdRef.current;
    const page = await bridge.hydraApi
      .get<unknown>(OFFICIAL_MESSAGES_PATH, {
        params: { language: languageRef.current },
      })
      .catch(() => null);
    if (requestId !== officialRequestIdRef.current) return;
    if (!isOfficialMessagesPage(page)) return;

    setConversations((current) =>
      applyOfficialPage(current, page, createConversation)
    );
  }, []);

  useEffect(() => {
    if (languageRef.current === language) return;
    languageRef.current = language;
    if (officialRevisionRef.current !== null) void loadOfficialConversation();
  }, [language, loadOfficialConversation]);

  const updateConversation = useCallback(
    (
      friendId: string,
      update: (conversation: ChatConversation) => ChatConversation
    ) => {
      setConversations((current) =>
        current.map((conversation) =>
          conversation.friend.id === friendId
            ? update(conversation)
            : conversation
        )
      );
    },
    []
  );

  /** Adds an empty conversation for `friend` unless one exists. */
  const ensureConversation = useCallback((friend: UserFriend) => {
    setConversations((current) =>
      current.some((conversation) => conversation.friend.id === friend.id)
        ? current.map((conversation) =>
            conversation.friend.id === friend.id
              ? {
                  ...conversation,
                  friend: { ...conversation.friend, ...friend },
                }
              : conversation
          )
        : [createConversation(friend), ...current]
    );
  }, []);

  // Presence and games come from the friends list, which stays live.
  useEffect(() => {
    if (friends.length === 0) return;
    const friendsById = new Map(friends.map((friend) => [friend.id, friend]));

    setConversations((current) =>
      current.map((conversation) => {
        const friend = friendsById.get(conversation.friend.id);
        return friend
          ? { ...conversation, friend: { ...conversation.friend, ...friend } }
          : conversation;
      })
    );
  }, [friends]);

  useEffect(() => {
    void loadConversations()
      .then(async () => {
        await bridge.refreshOfficialChat().catch(() => {});
        const unread = await bridge.getChatUnreadState().catch(() => null);
        officialRevisionRef.current = unread?.officialRevision ?? 0;
        await loadOfficialConversation();
      })
      .catch(() => {});

    const unsubscribeResync = bridge.onChatResync(() => {
      void loadConversations();
    });
    const unsubscribeUnread = bridge.onChatUnreadUpdated(
      ({ officialRevision }) => {
        if (
          officialRevisionRef.current === null ||
          officialRevision === undefined ||
          officialRevision === officialRevisionRef.current
        ) {
          return;
        }

        officialRevisionRef.current = officialRevision;
        void loadOfficialConversation();
      }
    );
    const unsubscribePresence = bridge.onFriendPresence(
      ({ friendId, isOnline }) => {
        updateConversation(friendId, (conversation) => ({
          ...conversation,
          friend: { ...conversation.friend, isOnline },
        }));
      }
    );

    return () => {
      unsubscribeResync();
      unsubscribeUnread();
      unsubscribePresence();
    };
  }, [loadConversations, loadOfficialConversation, updateConversation]);

  return {
    conversations,
    setConversations,
    updateConversation,
    ensureConversation,
    loadConversations,
  };
}

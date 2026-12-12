import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  BlockedIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  CommentIcon,
  CopyIcon,
  KebabHorizontalIcon,
  PersonAddIcon,
  PersonIcon,
  PlayIcon,
  SearchIcon,
  SidebarExpandIcon,
  SidebarCollapseIcon,
  XIcon,
} from "@primer/octicons-react";
import cn from "classnames";

import { Avatar, Button } from "@renderer/components";
import { DropdownMenu } from "@renderer/components/dropdown-menu/dropdown-menu";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useUserDetails } from "@renderer/hooks";
import SteamLogo from "@renderer/assets/steam-logo.svg?react";
import type { ChatUnreadState, FriendRequest, UserFriend } from "@types";
import { ChatTypingDots } from "@renderer/pages/chat-window/chat-friend-status";
import { ChatOfficialBadge } from "@renderer/pages/chat-window/chat-official-badge";
import { usePreviewTime } from "@renderer/pages/chat-window/chat-sidebar";
import {
  getConversationPreview,
  getLatestMessage,
  isOfficialAccount,
  sortConversationsByActivity,
} from "@renderer/pages/chat-window/chat-sidebar-layout";
import type { ChatConversation } from "@renderer/pages/chat-window/chat-types";
import { consumeAddFriendRequest } from "@renderer/pages/friends-window/add-friend-request";
import { useAddFriend } from "@renderer/pages/friends-window/use-add-friend";

import { bridge } from "@renderer/platform";

const MAX_BADGE_COUNT = 99;
const COPIED_FEEDBACK_MS = 1200;

const formatCount = (count: number) =>
  count > MAX_BADGE_COUNT ? `${MAX_BADGE_COUNT}+` : String(count);

interface DockRow {
  friend: UserFriend;
  /** Null for a friend the user never talked to. */
  conversation: ChatConversation | null;
  unread: number;
}

/** One entry of the virtualized list, in scroll order. */
type ListItem =
  | { kind: "requests" }
  | { kind: "skeleton" }
  | { kind: "empty" }
  | { kind: "row"; row: DockRow }
  | { kind: "offline" };

// First guesses; every item is measured once rendered.
const ITEM_ESTIMATES: Record<ListItem["kind"], number> = {
  requests: 44,
  skeleton: 280,
  empty: 64,
  row: 54,
  offline: 44,
};
const LIST_OVERSCAN = 8;
// 48px item plus the 2px gap between rail items.
const RAIL_ITEM_SIZE = 50;

const getItemKey = (item: ListItem) =>
  item.kind === "row" ? item.row.friend.id : item.kind;

export interface FriendsDockProps {
  friends: UserFriend[];
  isLoading: boolean;
  conversations: ChatConversation[];
  chatUnread: ChatUnreadState;
  friendRequests: FriendRequest[];
  /** Friends with a chat window, open or minimized. */
  windowIds: Set<string>;
  /** Narrow desktop: the list shows as a column of avatars. */
  isRail: boolean;
  onAcceptRequest: (userId: string) => void;
  onRefuseRequest: (userId: string) => void;
  onOpenChat: (friend: UserFriend) => void;
  onUndoFriendship: (friend: UserFriend) => void;
  onBlock: (friend: UserFriend) => void;
  onHide: () => void;
}

const byName = (a: UserFriend, b: UserFriend) =>
  a.displayName.localeCompare(b.displayName);

/**
 * Friends and conversations in one vertical list: conversations by latest
 * message (the official one pinned), then online friends (playing first),
 * then offline friends. A row opens that friend's chat window.
 */
export function FriendsDock({
  friends,
  isLoading,
  conversations,
  chatUnread,
  friendRequests,
  windowIds,
  isRail,
  onAcceptRequest,
  onRefuseRequest,
  onOpenChat,
  onUndoFriendship,
  onBlock,
  onHide,
}: Readonly<FriendsDockProps>) {
  const { t } = useTranslation("friends_window");
  const { t: tChat } = useTranslation("chat_window");
  const { t: tProfile } = useTranslation("user_profile");
  const { userDetails } = useUserDetails();

  const [query, setQuery] = useState("");
  const [isSearchOpen, setIsSearchOpen] = useState(false);
  const [isAddMode, setIsAddMode] = useState(false);
  const [requestsOpen, setRequestsOpen] = useState(false);
  const [offlineOpen, setOfflineOpen] = useState(true);
  const [railExpanded, setRailExpanded] = useState(false);
  const [isCopied, setIsCopied] = useState(false);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const codeInputRef = useRef<HTMLInputElement>(null);

  const friendIds = useMemo(
    () => new Set(friends.map((friend) => friend.id)),
    [friends]
  );
  const addFriend = useAddFriend({
    isFriend: (userId) => friendIds.has(userId),
    onOpenProfile: (userId) =>
      void bridge.openFriendProfileInMainWindow(userId),
  });

  // Other pages ask for the add friend form before opening the list.
  useEffect(() => {
    const openAddMode = () => {
      if (!consumeAddFriendRequest()) return;
      setIsAddMode(true);
      setRailExpanded(true);
      requestAnimationFrame(() => codeInputRef.current?.focus());
    };

    openAddMode();
    globalThis.addEventListener("storage", openAddMode);
    globalThis.addEventListener("hydra:add-friend-mode", openAddMode);
    return () => {
      globalThis.removeEventListener("storage", openAddMode);
      globalThis.removeEventListener("hydra:add-friend-mode", openAddMode);
    };
  }, []);

  const receivedRequests = friendRequests.filter(
    (request) => request.type === "RECEIVED"
  );
  const sentRequests = friendRequests.filter(
    (request) => request.type === "SENT"
  );

  const { conversationRows, onlineRows, offlineRows, onlineCount } =
    useMemo(() => {
      const friendsById = new Map(friends.map((friend) => [friend.id, friend]));
      const normalized = query.trim().toLocaleLowerCase();
      const matches = (friend: UserFriend) =>
        !normalized ||
        friend.displayName.toLocaleLowerCase().includes(normalized);

      const talkedTo = sortConversationsByActivity(
        conversations.filter((conversation) => getLatestMessage(conversation))
      );
      const talkedToIds = new Set(
        talkedTo.map((conversation) => conversation.friend.id)
      );

      const conversationRows: DockRow[] = talkedTo
        .map((conversation) => ({
          friend: {
            ...conversation.friend,
            ...friendsById.get(conversation.friend.id),
          },
          conversation,
          unread: conversation.unreadCount,
        }))
        .filter((row) => matches(row.friend));

      const toRow = (friend: UserFriend): DockRow => ({
        friend,
        conversation: null,
        unread: chatUnread.byFriend[friend.id] ?? 0,
      });
      const rest = friends.filter(
        (friend) => !talkedToIds.has(friend.id) && matches(friend)
      );

      return {
        conversationRows,
        onlineRows: rest
          .filter((friend) => friend.isOnline)
          .sort(
            (a, b) =>
              Number(Boolean(b.currentGame)) - Number(Boolean(a.currentGame)) ||
              byName(a, b)
          )
          .map(toRow),
        offlineRows: rest
          .filter((friend) => !friend.isOnline)
          .sort(byName)
          .map(toRow),
        onlineCount: friends.filter((friend) => friend.isOnline).length,
      };
    }, [friends, conversations, chatUnread, query]);

  const formatTime = usePreviewTime();

  // On a narrow window the expanded list would cover the new chat window.
  const openChat = (friend: UserFriend) => {
    setRailExpanded(false);
    onOpenChat(friend);
  };

  const toggleSearch = () => {
    setIsSearchOpen((open) => {
      if (open) setQuery("");
      else requestAnimationFrame(() => searchInputRef.current?.focus());
      return !open;
    });
  };

  const toggleAddMode = () => {
    setIsAddMode((open) => {
      if (!open) requestAnimationFrame(() => codeInputRef.current?.focus());
      return !open;
    });
    addFriend.changeFriendCode("");
  };

  const copyFriendCode = () => {
    if (!userDetails?.id) return;
    void navigator.clipboard.writeText(userDetails.id);
    setIsCopied(true);
    setTimeout(() => setIsCopied(false), COPIED_FEEDBACK_MS);
  };

  const renderAvatar = (friend: UserFriend, size: number) => (
    <span className="friends-dock__avatar">
      <Avatar
        size={size}
        src={friend.profileImageUrl}
        alt=""
        loading="lazy"
        decoding="async"
      />
      {!isOfficialAccount(friend) && (
        <span
          className={cn("friends-dock__orb", {
            "friends-dock__orb--online": friend.isOnline,
          })}
        />
      )}
    </span>
  );

  const renderLine = (row: DockRow) => {
    const { friend, conversation } = row;

    if (conversation?.isTyping) {
      return (
        <span className="friends-dock__line">
          <ChatTypingDots size="small" />
          <span className="friends-dock__line-text">
            {tChat("typing_short")}
          </span>
        </span>
      );
    }

    if (conversation) {
      const preview = getConversationPreview(conversation);
      if (!preview) {
        return (
          <span className="friends-dock__line">
            <span className="friends-dock__line-text">
              {isOfficialAccount(friend) ? tChat("official_subtitle") : ""}
            </span>
          </span>
        );
      }

      const prefix =
        preview.kind !== "removed" && preview.fromMe ? `${tChat("you")}: ` : "";
      let text = tChat("message_removed");
      if (preview.kind === "text") text = preview.text;
      if (preview.kind === "images") {
        text = tChat("quoted_images", { count: preview.count });
      }

      return (
        <span className="friends-dock__line">
          <span className="friends-dock__line-text">
            {prefix}
            {text}
          </span>
        </span>
      );
    }

    if (friend.currentGame) {
      return (
        <span className="friends-dock__line">
          {friend.currentGame.iconUrl ? (
            <img
              className="friends-dock__game-icon"
              alt=""
              width={14}
              height={14}
              src={friend.currentGame.iconUrl}
            />
          ) : (
            <SteamLogo width={14} height={14} />
          )}
          <span className="friends-dock__line-text">
            {friend.currentGame.title}
          </span>
        </span>
      );
    }

    return (
      <span className="friends-dock__line">
        <span className="friends-dock__line-text">
          {friend.isOnline ? t("online") : t("offline")}
        </span>
      </span>
    );
  };

  const renderMenu = (friend: UserFriend) => {
    const currentGame = friend.currentGame;

    return (
      <DropdownMenu
        align="end"
        items={[
          {
            icon: <CommentIcon size={16} />,
            label: tChat("message_placeholder", { name: friend.displayName }),
            track: "chat_open",
            onClick: () => openChat(friend),
          },
          {
            icon: <PersonIcon size={16} />,
            label: tChat("view_profile"),
            track: "friend_profile",
            onClick: () => void bridge.openFriendProfileInMainWindow(friend.id),
          },
          {
            icon: <PlayIcon size={16} />,
            label: currentGame
              ? tChat("open_game", { game: currentGame.title })
              : "",
            show: Boolean(currentGame),
            onClick: () => {
              if (currentGame) {
                void bridge.openGameInMainWindow(
                  buildGameDetailsPath(currentGame)
                );
              }
            },
          },
          {
            icon: <XIcon size={16} />,
            label: tProfile("undo_friendship"),
            show: friendIds.has(friend.id),
            track: "friend_remove",
            onClick: () => onUndoFriendship(friend),
          },
          {
            icon: <BlockedIcon size={16} />,
            label: tProfile("block_user"),
            track: "friend_block",
            onClick: () => onBlock(friend),
          },
        ]}
      >
        <button
          type="button"
          className="friends-dock__more"
          aria-label={t("more_options", { name: friend.displayName })}
          title={t("more_options", { name: friend.displayName })}
        >
          <KebabHorizontalIcon size={16} />
        </button>
      </DropdownMenu>
    );
  };

  const renderRow = (row: DockRow) => {
    const { friend, conversation, unread } = row;
    const isOfficial = isOfficialAccount(friend);
    const time = conversation
      ? formatTime(getLatestMessage(conversation)?.createdAt)
      : null;
    const label =
      unread > 0
        ? `${t("open_chat_with", { name: friend.displayName })}, ${t(
            "unread_messages",
            { count: unread }
          )}`
        : t("open_chat_with", { name: friend.displayName });

    return (
      <div
        className={cn("friends-dock__row", {
          "friends-dock__row--open": windowIds.has(friend.id),
          "friends-dock__row--unread": unread > 0,
          "friends-dock__row--offline": !conversation && !friend.isOnline,
        })}
      >
        <button
          data-track="chat_open"
          type="button"
          className="friends-dock__row-main"
          onClick={() => openChat(friend)}
          aria-label={label}
        >
          {renderAvatar(friend, 32)}
          <span className="friends-dock__row-text">
            <span className="friends-dock__name">
              <span className="friends-dock__name-text">
                {friend.displayName}
              </span>
              {isOfficial && <ChatOfficialBadge size={13} />}
            </span>
            {renderLine(row)}
          </span>
          {(time || unread > 0) && (
            <span className="friends-dock__meta">
              {time && <span className="friends-dock__time">{time}</span>}
              {unread > 0 && (
                <span className="friends-dock__count" aria-hidden="true">
                  {formatCount(unread)}
                </span>
              )}
            </span>
          )}
        </button>
        {!isOfficial && renderMenu(friend)}
      </div>
    );
  };

  const renderRequest = (request: FriendRequest, actions: React.ReactNode) => (
    <li key={request.id} className="friends-dock__request">
      <button
        data-track="friend_profile"
        type="button"
        className="friends-dock__request-profile"
        onClick={() => void bridge.openFriendProfileInMainWindow(request.id)}
      >
        <Avatar size={32} src={request.profileImageUrl} alt="" />
        <span className="friends-dock__name-text">{request.displayName}</span>
      </button>
      <span className="friends-dock__request-actions">{actions}</span>
    </li>
  );

  const isEmpty =
    !isLoading &&
    conversationRows.length + onlineRows.length + offlineRows.length === 0;

  // Only the rows in view are in the DOM; a few hundred friends and
  // conversations stay cheap to scroll and to update.
  const listItems: ListItem[] = [];
  if (receivedRequests.length > 0) listItems.push({ kind: "requests" });
  if (isLoading && conversationRows.length === 0) {
    listItems.push({ kind: "skeleton" });
  }
  if (isEmpty) listItems.push({ kind: "empty" });
  for (const row of conversationRows) listItems.push({ kind: "row", row });
  for (const row of onlineRows) listItems.push({ kind: "row", row });
  if (offlineRows.length > 0) {
    listItems.push({ kind: "offline" });
    if (offlineOpen) {
      for (const row of offlineRows) listItems.push({ kind: "row", row });
    }
  }

  const listScrollRef = useRef<HTMLDivElement>(null);
  const listVirtualizer = useVirtualizer({
    count: listItems.length,
    getScrollElement: () => listScrollRef.current,
    estimateSize: (index) => ITEM_ESTIMATES[listItems[index].kind],
    getItemKey: (index) => getItemKey(listItems[index]),
    overscan: LIST_OVERSCAN,
  });

  const railRows = [...conversationRows, ...onlineRows];
  const railScrollRef = useRef<HTMLDivElement>(null);
  const railVirtualizer = useVirtualizer({
    count: railRows.length,
    getScrollElement: () => railScrollRef.current,
    estimateSize: () => RAIL_ITEM_SIZE,
    getItemKey: (index) => railRows[index].friend.id,
    overscan: LIST_OVERSCAN,
  });

  const renderListItem = (item: ListItem) => {
    switch (item.kind) {
      case "row":
        return renderRow(item.row);
      case "skeleton":
        return (
          <ul className="friends-dock__list" aria-hidden="true">
            {[0, 1, 2, 3, 4].map((index) => (
              <li key={index} className="friends-dock__skeleton">
                <span className="friends-dock__skeleton-avatar" />
                <span className="friends-dock__skeleton-lines">
                  <span />
                  <span />
                </span>
              </li>
            ))}
          </ul>
        );
      case "empty":
        return (
          <p className="friends-dock__empty">
            {query.trim() ? t("no_results") : tProfile("no_friends_yet")}
          </p>
        );
      case "offline":
        return (
          <button
            type="button"
            className="friends-dock__section"
            onClick={() => setOfflineOpen((open) => !open)}
            aria-expanded={offlineOpen}
          >
            {offlineOpen ? (
              <ChevronDownIcon size={14} />
            ) : (
              <ChevronRightIcon size={14} />
            )}
            {t("offline")} · {offlineRows.length}
          </button>
        );
      case "requests":
        return (
          <>
            <button
              type="button"
              className="friends-dock__requests-toggle"
              onClick={() => setRequestsOpen((open) => !open)}
              aria-expanded={requestsOpen}
            >
              <PersonAddIcon size={16} />
              <span className="friends-dock__requests-label">
                {t("friend_requests_count", {
                  count: receivedRequests.length,
                })}
              </span>
              {requestsOpen ? (
                <ChevronDownIcon size={16} />
              ) : (
                <ChevronRightIcon size={16} />
              )}
            </button>
            {requestsOpen && (
              <ul className="friends-dock__requests">
                {receivedRequests.map((request) =>
                  renderRequest(
                    request,
                    <>
                      <button
                        data-track="friend_request_refuse"
                        type="button"
                        className="friends-dock__icon-button friends-dock__icon-button--outline"
                        onClick={() => onRefuseRequest(request.id)}
                        aria-label={t("refuse")}
                        title={t("refuse")}
                      >
                        <XIcon size={14} />
                      </button>
                      <button
                        data-track="friend_request_accept"
                        type="button"
                        className="friends-dock__accept"
                        onClick={() => onAcceptRequest(request.id)}
                      >
                        {t("accept")}
                      </button>
                    </>
                  )
                )}
              </ul>
            )}
          </>
        );
    }
  };

  // Narrow desktop: avatars only, with the full list a click away.
  if (isRail && !railExpanded) {
    return (
      <aside
        className="friends-dock friends-dock--rail"
        aria-label={t("title")}
      >
        <button
          type="button"
          className="friends-dock__icon-button"
          onClick={() => setRailExpanded(true)}
          aria-label={t("show_full_list")}
          title={t("show_full_list")}
        >
          <SidebarCollapseIcon size={16} />
        </button>
        <span className="friends-dock__rail-divider" aria-hidden="true" />
        <div ref={railScrollRef} className="friends-dock__rail-scroll">
          <ul
            className="friends-dock__virtual"
            style={{ height: railVirtualizer.getTotalSize() }}
          >
            {railVirtualizer.getVirtualItems().map((virtualItem) => {
              const { friend, unread } = railRows[virtualItem.index];

              return (
                <li
                  key={virtualItem.key}
                  className="friends-dock__virtual-item friends-dock__rail-slot"
                  style={{ transform: `translateY(${virtualItem.start}px)` }}
                  aria-setsize={railRows.length}
                  aria-posinset={virtualItem.index + 1}
                >
                  <button
                    data-track="chat_open"
                    type="button"
                    className={cn("friends-dock__rail-item", {
                      "friends-dock__rail-item--open": windowIds.has(friend.id),
                    })}
                    onClick={() => openChat(friend)}
                    aria-label={t("open_chat_with", {
                      name: friend.displayName,
                    })}
                    title={friend.displayName}
                  >
                    {renderAvatar(friend, 36)}
                    {unread > 0 && (
                      <span
                        className="friends-dock__count friends-dock__count--rail"
                        aria-hidden="true"
                      >
                        {formatCount(unread)}
                      </span>
                    )}
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
      </aside>
    );
  }

  return (
    <aside
      className={cn("friends-dock", {
        "friends-dock--overlay": isRail,
      })}
      aria-label={t("title")}
    >
      <header className="friends-dock__header">
        <h2 className="friends-dock__title">{t("title")}</h2>
        <span className="friends-dock__subtitle">
          {t("online_count", { count: onlineCount })}
        </span>
        <button
          type="button"
          className={cn("friends-dock__icon-button", {
            "friends-dock__icon-button--active": isSearchOpen,
          })}
          onClick={toggleSearch}
          aria-pressed={isSearchOpen}
          aria-label={t("search_placeholder")}
          title={t("search_placeholder")}
        >
          <SearchIcon size={16} />
        </button>
        <button
          data-track="friend_add"
          type="button"
          className={cn("friends-dock__icon-button", {
            "friends-dock__icon-button--active": isAddMode,
          })}
          onClick={toggleAddMode}
          aria-pressed={isAddMode}
          aria-label={t("add_friend")}
          title={t("add_friend")}
        >
          <PersonAddIcon size={16} />
        </button>
        {isRail ? (
          <button
            type="button"
            className="friends-dock__icon-button"
            onClick={() => setRailExpanded(false)}
            aria-label={t("collapse_list")}
            title={t("collapse_list")}
          >
            <SidebarExpandIcon size={16} />
          </button>
        ) : (
          <button
            data-track="friends_toggle"
            type="button"
            className="friends-dock__icon-button"
            onClick={onHide}
            aria-label={t("hide_list")}
            title={t("hide_list")}
          >
            <XIcon size={16} />
          </button>
        )}
      </header>

      {isSearchOpen && (
        <div className="friends-dock__field">
          <SearchIcon size={14} className="friends-dock__field-icon" />
          <input
            ref={searchInputRef}
            type="search"
            value={query}
            spellCheck={false}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                event.preventDefault();
                toggleSearch();
              }
            }}
            placeholder={t("search_placeholder")}
            aria-label={t("search_placeholder")}
            className="friends-dock__field-input"
          />
        </div>
      )}

      {isAddMode && (
        <div className="friends-dock__add">
          <div className="friends-dock__field friends-dock__field--flush">
            <PersonAddIcon size={14} className="friends-dock__field-icon" />
            <input
              ref={codeInputRef}
              type="text"
              value={addFriend.friendCode}
              spellCheck={false}
              onChange={(event) =>
                addFriend.changeFriendCode(event.target.value)
              }
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void addFriend.sendRequest();
                } else if (event.key === "Escape") {
                  event.preventDefault();
                  toggleAddMode();
                }
              }}
              placeholder={tProfile("friend_code")}
              aria-label={tProfile("friend_code")}
              className="friends-dock__field-input"
            />
          </div>
          <div className="friends-dock__add-actions">
            <Button
              data-track="friend_request_send"
              theme="primary"
              disabled={addFriend.isSending}
              onClick={() => void addFriend.sendRequest()}
            >
              {addFriend.isSending
                ? tProfile("sending")
                : t("send_friend_request")}
            </Button>
            <Button
              data-track="friend_profile"
              theme="outline"
              disabled={addFriend.isSending}
              onClick={() => void addFriend.openProfile()}
            >
              {tProfile("see_profile")}
            </Button>
          </div>
          {userDetails?.id && (
            <button
              data-track="profile_copy_code"
              type="button"
              className="friends-dock__own-code"
              onClick={copyFriendCode}
              title={t("copy_friend_code")}
            >
              <span>{t("your_friend_code")}</span>
              <span className="friends-dock__own-code-value">
                {isCopied ? t("copied") : userDetails.id}
              </span>
              {isCopied ? <CheckIcon size={14} /> : <CopyIcon size={14} />}
            </button>
          )}
          {sentRequests.length > 0 && (
            <ul className="friends-dock__requests">
              {sentRequests.map((request) =>
                renderRequest(
                  request,
                  <button
                    data-track="friend_request_cancel"
                    type="button"
                    className="friends-dock__icon-button friends-dock__icon-button--outline"
                    onClick={() => addFriend.cancelSentRequest(request.id)}
                    aria-label={tProfile("cancel_request")}
                    title={tProfile("cancel_request")}
                  >
                    <XIcon size={14} />
                  </button>
                )
              )}
            </ul>
          )}
        </div>
      )}

      <div
        ref={listScrollRef}
        className="friends-dock__scroll"
        aria-busy={isLoading}
      >
        <ul
          className="friends-dock__virtual"
          style={{ height: listVirtualizer.getTotalSize() }}
        >
          {listVirtualizer.getVirtualItems().map((virtualItem) => (
            <li
              key={virtualItem.key}
              ref={listVirtualizer.measureElement}
              data-index={virtualItem.index}
              className="friends-dock__virtual-item"
              style={{ transform: `translateY(${virtualItem.start}px)` }}
            >
              {renderListItem(listItems[virtualItem.index])}
            </li>
          ))}
        </ul>
      </div>
    </aside>
  );
}

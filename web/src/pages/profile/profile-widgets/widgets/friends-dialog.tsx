import { useMemo, useRef, useState, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { SearchIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { useFormat } from "@renderer/hooks";
import { ProfileDialog } from "../../dialogs/profile-dialog";
import { isPlainLeftClick } from "../../is-plain-left-click";
import { useAddFriend } from "../../profile-content/use-add-friend";
import { AddFriendBar } from "./friends-add-bar";
import { SentRequests } from "./friends-sent-requests";
import type { WidgetFriend } from "./friends-api";
import { matchesSearch, toSearchText } from "../search-text";
import { FriendRow, FriendRowPlaceholder } from "./friends-row";
import { useAllFriends } from "./use-all-friends";
import "./friends-dialog.scss";

const MAX_PLACEHOLDERS = 8;

interface FriendsDialogProps {
  userId: string;
  isMe: boolean;
  total: number | null;
  online: number | null;
  onClose: () => void;
}

interface FriendGroup {
  id: string;
  title: string | null;
  friends: WidgetFriend[];
}

export function FriendsDialog({
  userId,
  isMe,
  total: knownTotal,
  online: knownOnline,
  onClose,
}: Readonly<FriendsDialogProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const [query, setQuery] = useState("");
  const { data, status, retry } = useAllFriends(userId, isMe);
  const searchRef = useRef<HTMLInputElement>(null);
  const adding = useAddFriend(isMe, onClose);

  const friends = useMemo(() => data?.friends ?? [], [data]);
  const isDone = status === "done";
  const needle = toSearchText(query);
  const matches = useMemo(
    () =>
      needle
        ? friends.filter((friend) =>
            matchesSearch(needle, [friend.displayName])
          )
        : friends,
    [friends, needle]
  );

  const total = data?.total ?? knownTotal;
  const count = total === null ? undefined : formatNumber(total);
  const online = isDone
    ? friends.filter((friend) => friend.isOnline).length
    : (data?.online ?? knownOnline);

  const groups = useMemo<FriendGroup[]>(() => {
    if (!isMe) return [{ id: "all", title: null, friends: matches }];
    const on = matches.filter((friend) => friend.isOnline);
    const off = matches.filter((friend) => !friend.isOnline);
    const isWhole = !needle && !isDone && online !== null && total !== null;
    const onCount = isWhole ? Math.max(online, on.length) : on.length;
    const offCount = isWhole
      ? Math.max(total - onCount, off.length)
      : off.length;
    return [
      {
        id: "online",
        title: t("widget_friends_group_online", {
          count: formatNumber(onCount),
        }),
        friends: on,
      },
      {
        id: "offline",
        title: t("widget_friends_group_offline", {
          count: formatNumber(offCount),
        }),
        friends: off,
      },
    ];
  }, [isMe, matches, needle, isDone, online, total, t, formatNumber]);

  const tryAgain = () => {
    searchRef.current?.focus();
    retry();
  };

  const closeOnVisit = (event: MouseEvent) => {
    if (isPlainLeftClick(event)) onClose();
  };

  return (
    <ProfileDialog
      className="friends-dialog"
      title={t("widget_friends_name")}
      detail={
        isMe && online !== null
          ? t("widget_friends_online", { count: online })
          : count
      }
      initialFocusRef={searchRef}
      onClose={onClose}
    >
      <label className="friends-dialog__search">
        <SearchIcon size={16} />
        <input
          ref={searchRef}
          type="search"
          spellCheck={false}
          value={query}
          placeholder={t("widget_friends_search")}
          aria-label={t("widget_friends_search")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>
      <div
        className="friends-dialog__list profile-dialog__scroll"
        aria-busy={status === "loading"}
      >
        {isMe && !needle && (
          <SentRequests
            requests={adding.sentRequests}
            onCancel={adding.cancelRequest}
            onVisit={closeOnVisit}
          />
        )}
        {groups.map(
          (group) =>
            group.friends.length > 0 && (
              <section key={group.id}>
                {group.title && (
                  <h4 className="friends-dialog__group profile-dialog__heading">
                    {group.title}
                  </h4>
                )}
                {group.friends.map((friend) => (
                  <FriendRow
                    key={friend.id}
                    friend={friend}
                    onClick={closeOnVisit}
                  />
                ))}
              </section>
            )
        )}
        {!data &&
          status === "loading" &&
          Array.from(
            {
              length: Math.min(
                MAX_PLACEHOLDERS,
                (knownTotal ?? MAX_PLACEHOLDERS) || 1
              ),
            },
            (_, index) => <FriendRowPlaceholder key={index} />
          )}
        {data && status === "loading" && (
          <div className="friends-dialog__more" role="status">
            <span className="friends-dialog__spinner" aria-hidden="true" />
            {t("loading")}
          </div>
        )}
        {status === "error" && (
          <div className="friends-dialog__error" role="alert">
            <p>{t("widget_friends_load_error")}</p>
            <Button theme="outline" size="small" onClick={tryAgain}>
              {t("profile_layout_retry")}
            </Button>
          </div>
        )}
        {isDone && matches.length === 0 && (
          <p className="profile-dialog__empty" role="status">
            {needle ? t("widget_friends_no_match") : t("widget_friends_empty")}
          </p>
        )}
      </div>
      {isMe && <AddFriendBar adding={adding} />}
    </ProfileDialog>
  );
}

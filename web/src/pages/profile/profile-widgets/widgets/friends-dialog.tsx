import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { SearchIcon } from "@primer/octicons-react";
import { Button, Modal } from "@renderer/components";
import { useFormat } from "@renderer/hooks";
import { useFocusTrap } from "@renderer/hooks/use-focus-trap";
import { isPlainLeftClick } from "../../is-plain-left-click";
import type { WidgetFriend } from "./friends-api";
import { FriendRow, FriendRowPlaceholder } from "./friends-row";
import { useAllFriends } from "./use-all-friends";
import "./friends-dialog.scss";

const MAX_PLACEHOLDERS = 8;

const searchable = (text: string) =>
  text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLocaleLowerCase();

interface FriendsDialogProps {
  userId: string;
  isMe: boolean;
  total: number;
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
  const titleId = useId();
  const dialogRef = useRef<HTMLElement | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  useFocusTrap(dialogRef, true);
  useEffect(() => {
    dialogRef.current?.setAttribute("aria-labelledby", titleId);
    searchRef.current?.focus();
  }, [titleId]);

  const friends = useMemo(() => data?.friends ?? [], [data]);
  const isDone = status === "done";
  const needle = searchable(query.trim());
  const matches = useMemo(
    () =>
      needle
        ? friends.filter((friend) =>
            searchable(friend.displayName).includes(needle)
          )
        : friends,
    [friends, needle]
  );

  const total = data?.total ?? knownTotal;
  const online = isDone
    ? friends.filter((friend) => friend.isOnline).length
    : (data?.online ?? knownOnline);

  const groups = useMemo<FriendGroup[]>(() => {
    if (!isMe) return [{ id: "all", title: null, friends: matches }];
    const on = matches.filter((friend) => friend.isOnline);
    const off = matches.filter((friend) => !friend.isOnline);
    const isWhole = !needle && !isDone && online !== null;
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
    <Modal
      visible
      className="friends-dialog"
      backdropClassName="friends-dialog-backdrop"
      noContentPadding
      onClose={onClose}
      title={
        <>
          <span id={titleId}>{t("widget_friends_name")}</span>
          <em className="friends-dialog__count">
            {isMe && online !== null
              ? t("widget_friends_online", { count: online })
              : formatNumber(total)}
          </em>
        </>
      }
    >
      <div
        className="friends-dialog__body"
        ref={(element) => {
          dialogRef.current =
            element?.closest<HTMLElement>("[role=dialog]") ?? null;
        }}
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
        <div className="friends-dialog__list" aria-busy={status === "loading"}>
          {groups.map(
            (group) =>
              group.friends.length > 0 && (
                <section key={group.id}>
                  {group.title && (
                    <h4 className="friends-dialog__group">{group.title}</h4>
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
              { length: Math.min(MAX_PLACEHOLDERS, knownTotal || 1) },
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
            <p className="friends-dialog__empty" role="status">
              {needle
                ? t("widget_friends_no_match")
                : t("widget_friends_empty")}
            </p>
          )}
        </div>
      </div>
    </Modal>
  );
}

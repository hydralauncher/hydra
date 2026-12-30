import type { FormEvent, MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { PersonAddIcon } from "@primer/octicons-react";
import { Link } from "react-router";
import { Button } from "@renderer/components";
import { useUserDetails } from "@renderer/hooks";
import { useAddFriend } from "@renderer/pages/friends-window/use-add-friend";
import { buildProfilePath } from "@shared";
import type { FriendRequest } from "@types";
import type { WidgetFriend } from "./friends-api";
import { FriendAvatar } from "./friends-avatar";
import { FriendRowPlaceholder } from "./friends-row";
import { useFriendByCode } from "./use-friend-by-code";

interface AddFriendBarProps {
  friends: WidgetFriend[];
  sentRequests: FriendRequest[];
  onVisit: (event: MouseEvent) => void;
}

export function AddFriendBar({
  friends,
  sentRequests,
  onVisit,
}: Readonly<AddFriendBarProps>) {
  const { t } = useTranslation("user_profile");
  const { t: tFriends } = useTranslation("friends_window");
  const { userDetails } = useUserDetails();
  const isFriend = (userId: string) => friends.some(({ id }) => id === userId);
  const { friendCode, changeFriendCode, isSending, sendRequest } = useAddFriend(
    { isFriend, onOpenProfile: () => undefined }
  );
  const lookup = useFriendByCode(friendCode);

  const blockedReason = () => {
    if (friendCode === userDetails?.id) return tFriends("cannot_add_yourself");
    if (isFriend(friendCode)) return tFriends("already_friends");
    if (sentRequests.some(({ id }) => id === friendCode)) return t("pending");
    return null;
  };
  const reason = blockedReason();

  const submit = (event: FormEvent) => {
    event.preventDefault();
    void sendRequest();
  };

  return (
    <form className="friends-dialog__add" onSubmit={submit}>
      <div aria-live="polite">
        {lookup.status === "loading" && <FriendRowPlaceholder />}
        {lookup.status === "missing" && (
          <p className="friends-dialog__add-note">
            {tFriends("friend_code_not_found")}
          </p>
        )}
        {lookup.status === "error" && (
          <p className="friends-dialog__add-note">{t("try_again")}</p>
        )}
        {lookup.status === "found" && (
          <div className="friends-dialog__request">
            <Link
              to={buildProfilePath(friendCode)}
              className="friends-row"
              draggable={false}
              data-track="friend_profile"
              onClick={onVisit}
            >
              <FriendAvatar
                friend={{ ...lookup.person, isOnline: false }}
                hasStatus={false}
              />
              <span className="friends-row__text">
                <b>{lookup.person.displayName}</b>
                {reason && <span className="friends-row__line">{reason}</span>}
              </span>
            </Link>
            {!reason && (
              <Button
                type="submit"
                size="small"
                data-track="friend_request_send"
                disabled={isSending}
              >
                {isSending ? t("sending") : t("add")}
              </Button>
            )}
          </div>
        )}
      </div>
      <label className="friends-dialog__search">
        <PersonAddIcon size={16} />
        <input
          type="text"
          autoComplete="off"
          spellCheck={false}
          value={friendCode}
          placeholder={t("widget_friends_add")}
          aria-label={t("widget_friends_add")}
          onChange={(event) => changeFriendCode(event.target.value)}
        />
      </label>
    </form>
  );
}

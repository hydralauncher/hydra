import type { FormEvent, MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { AnimatePresence, motion } from "framer-motion";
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

const RESULT_HEIGHT_PX = 60;
const RESULT_MOTION = {
  duration: 0.45,
  ease: [0.22, 1, 0.36, 1],
} as const;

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
      <h4 className="profile-dialog__heading">{tFriends("add_friend")}</h4>
      <div aria-live="polite">
        <AnimatePresence initial={false}>
          {lookup.status !== "idle" && (
            <motion.div
              key="result"
              className="friends-dialog__result"
              initial={{ height: 0, opacity: 0 }}
              animate={{ height: RESULT_HEIGHT_PX, opacity: 1 }}
              exit={{ height: 0, opacity: 0 }}
              transition={RESULT_MOTION}
            >
              <motion.div
                key={lookup.status}
                initial={{ opacity: 0, y: 16, scale: 0.96 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                transition={RESULT_MOTION}
              >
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
                      {reason && (
                        <span className="friends-row__line">{reason}</span>
                      )}
                    </span>
                  </Link>
                )}
              </motion.div>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
      <div className="friends-dialog__add-field">
        <label className="friends-dialog__search">
          <PersonAddIcon size={16} />
          <input
            type="text"
            autoComplete="off"
            spellCheck={false}
            value={friendCode}
            placeholder={t("friend_code")}
            aria-label={t("friend_code")}
            onChange={(event) => changeFriendCode(event.target.value)}
          />
        </label>
        <Button
          type="submit"
          data-track="friend_request_send"
          disabled={isSending}
        >
          {isSending ? t("sending") : t("add")}
        </Button>
      </div>
    </form>
  );
}

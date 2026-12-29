import { useTranslation } from "react-i18next";
import type { WidgetFriend } from "../widgets/friends-api";
import { FriendAvatar } from "../widgets/friends-avatar";
import { useFriendsPreview } from "../widgets/friends-preview";
import { useFriendText } from "../widgets/use-friend-text";

const MAX_FRIEND_ROWS = 8;

function FriendTipRow({ friend }: Readonly<{ friend: WidgetFriend }>) {
  const { game, status } = useFriendText()(friend);
  const line = game ?? status;
  return (
    <li>
      <FriendAvatar friend={friend} />
      <div>
        <b>{friend.displayName}</b>
        {line && <i>{line}</i>}
      </div>
    </li>
  );
}

interface FriendsTipProps {
  userId: string;
  isMe: boolean;
  count: number;
  shownIds: readonly string[];
}

export function FriendsTip({
  userId,
  isMe,
  count,
  shownIds,
}: Readonly<FriendsTipProps>) {
  const { t } = useTranslation("user_profile");
  const rows = Math.min(count, MAX_FRIEND_ROWS);
  const { friends, hasFailed } = useFriendsPreview(
    userId,
    isMe,
    shownIds.length + rows
  );
  const rest = friends
    ?.filter((friend) => !shownIds.includes(friend.id))
    .slice(0, rows);
  const isListed = !hasFailed && rest?.length !== 0;

  return (
    <>
      <b className="cursor-tip__title">{t("widget_friends_more", { count })}</b>
      {isListed && (
        <ul className="cursor-tip__friends">
          {rest
            ? rest.map((friend) => (
                <FriendTipRow key={friend.id} friend={friend} />
              ))
            : Array.from({ length: rows }, (_, index) => (
                <li key={index} className="cursor-tip__friends-waiting" />
              ))}
        </ul>
      )}
    </>
  );
}

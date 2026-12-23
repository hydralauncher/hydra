import type { WidgetFriend } from "../widgets/friends-api";
import { FriendAvatar } from "../widgets/friends-avatar";
import { useFriendText } from "../widgets/use-friend-text";

export function FriendTip({ friend }: Readonly<{ friend: WidgetFriend }>) {
  const { game, status } = useFriendText()(friend);
  return (
    <>
      <div className="cursor-tip__friend">
        <FriendAvatar friend={friend} />
        <div>
          <b>{friend.displayName}</b>
          {status && <span>{status}</span>}
        </div>
      </div>
      {game && (
        <div className="cursor-tip__playing">
          {friend.currentGame?.iconUrl && (
            <img src={friend.currentGame.iconUrl} alt="" />
          )}
          <span>{game}</span>
        </div>
      )}
    </>
  );
}

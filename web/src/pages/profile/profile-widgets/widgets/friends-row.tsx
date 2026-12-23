import type { MouseEvent } from "react";
import cn from "classnames";
import { Link } from "react-router";
import { buildProfilePath } from "@shared";
import { useTip } from "../tooltip/use-tip";
import type { WidgetFriend } from "./friends-api";
import { FriendAvatar } from "./friends-avatar";
import { useFriendText } from "./use-friend-text";
import "./friends-row.scss";

interface FriendRowProps {
  friend: WidgetFriend;
  hasTip?: boolean;
  onClick?: (event: MouseEvent) => void;
}

export function FriendRow({
  friend,
  hasTip = false,
  onClick,
}: Readonly<FriendRowProps>) {
  const tip = useTip();
  const { game, status } = useFriendText()(friend);
  const line = game ?? status;
  return (
    <Link
      to={buildProfilePath(friend.id)}
      className="friends-row"
      aria-label={[friend.displayName, status, game].filter(Boolean).join(", ")}
      draggable={false}
      onClick={onClick}
      {...(hasTip ? tip({ kind: "friend", friend }) : {})}
    >
      <FriendAvatar friend={friend} />
      <span className="friends-row__text">
        <b>{friend.displayName}</b>
        {line && (
          <span
            className={cn("friends-row__line", {
              "friends-row__line--playing": game,
            })}
          >
            {line}
          </span>
        )}
      </span>
    </Link>
  );
}

export function FriendRowPlaceholder() {
  return (
    <span className="friends-row friends-row--waiting" aria-hidden="true">
      <span className="friends-avatar" />
      <span className="friends-row__text">
        <i />
        <i />
      </span>
    </span>
  );
}

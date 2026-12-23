import { useContext, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { buildProfilePath } from "@shared";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { useTip } from "../tooltip/use-tip";
import type { WidgetFriend } from "./friends-api";
import { FriendAvatar } from "./friends-avatar";
import { FriendsDialog } from "./friends-dialog";
import { useElementSize } from "./use-element-size";
import { useFriendText } from "./use-friend-text";
import { useWidgetFriends } from "./use-widget-friends";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./friends-widget.scss";

const MAX_FACES = 5;
const FACE_STEP = 28;
const FACE_OVERLAP = 8;
const MORE_PADDING = 14;
const MORE_LETTER = 6.9;

function fitFaces(
  total: number,
  width: number,
  formatNumber: (value: number) => string
) {
  for (let faces = Math.min(MAX_FACES, total); faces > 1; faces -= 1) {
    const rest = total - faces;
    const letters = rest > 0 ? formatNumber(rest).length + 1 : 0;
    const more = letters
      ? Math.max(FACE_STEP, letters * MORE_LETTER + MORE_PADDING - FACE_OVERLAP)
      : 0;
    if (faces * FACE_STEP + FACE_OVERLAP + more <= width) return faces;
  }
  return Math.min(1, total);
}

function FriendFace({ friend }: Readonly<{ friend: WidgetFriend }>) {
  const tip = useTip();
  const { game, status } = useFriendText()(friend);
  return (
    <Link
      to={buildProfilePath(friend.id)}
      className="friends__face"
      aria-label={[friend.displayName, status, game].filter(Boolean).join(", ")}
      draggable={false}
      {...tip({ kind: "friend", friend })}
    >
      <FriendAvatar friend={friend} hasStatus={false} />
    </Link>
  );
}

export function FriendsWidget({
  widgetId,
  settings,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile, isMe } = useContext(userProfileContext);
  const [isListOpen, setIsListOpen] = useState(false);
  const [facesRef, { width }] = useElementSize<HTMLDivElement>();
  const { total, online, friends, pending } = useWidgetFriends(
    widgetId,
    settings,
    MAX_FACES
  );
  const label = t("widget_friends_name");

  if (total === 0 && friends.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_friends_empty")} />;
  }

  const fitting = width ? fitFaces(total, width, formatNumber) : MAX_FACES;
  const faces = friends.slice(0, fitting);
  const waiting = Math.min(pending, fitting - faces.length);
  const rest = total - faces.length - waiting;
  const openList = () => setIsListOpen(true);

  return (
    <>
      <div className="friends" inert={isEditing}>
        <div className="friends__head">
          <span className="widget-text__label">{label}</span>
          <button
            type="button"
            className="friends__all"
            onClick={openList}
            data-under-bar
          >
            {t("widget_friends_see_all")}
          </button>
        </div>
        <div className="friends__faces" ref={facesRef}>
          {faces.map((friend) => (
            <FriendFace key={friend.id} friend={friend} />
          ))}
          {Array.from({ length: waiting }, (_, index) => (
            <span key={index} className="friends__face" />
          ))}
          {rest > 0 && (
            <button
              type="button"
              className="friends__face friends__face--more"
              onClick={openList}
              aria-label={t("widget_friends_more", { count: rest })}
            >
              +{formatNumber(rest)}
            </button>
          )}
        </div>
        <span className="friends__total">{formatNumber(total)}</span>
        {online !== null && (
          <span className="widget-text__meta">
            <i className="friends__dot" />
            {t("widget_friends_online", { count: online })}
          </span>
        )}
      </div>
      {isListOpen && userProfile && (
        <FriendsDialog
          userId={userProfile.id}
          isMe={isMe}
          total={total}
          online={online}
          onClose={() => setIsListOpen(false)}
        />
      )}
    </>
  );
}

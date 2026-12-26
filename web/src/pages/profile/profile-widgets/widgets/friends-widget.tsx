import { useContext, useState } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { buildProfilePath } from "@shared";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import {
  NARROW_ROW_GAP,
  NARROW_ROW_HEIGHT,
  ROW_GAP,
  ROW_HEIGHT,
} from "../canvas/canvas-constants";
import { useNarrow } from "../canvas/use-narrow";
import { useTip } from "../tooltip/use-tip";
import type { WidgetFriend } from "./friends-api";
import { FriendAvatar } from "./friends-avatar";
import { FriendsDialog } from "./friends-dialog";
import { FriendRow, FriendRowPlaceholder } from "./friends-row";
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
const LIST_INSET = 52;
const LIST_STEP = 46;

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

function rowsIn(cells: number, isNarrow: boolean) {
  const height = isNarrow ? NARROW_ROW_HEIGHT : ROW_HEIGHT;
  const gap = isNarrow ? NARROW_ROW_GAP : ROW_GAP;
  const frame = cells * (height + gap) - gap;
  return Math.max(1, Math.floor((frame - LIST_INSET) / LIST_STEP));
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

interface FriendsViewProps {
  total: number;
  online: number | null;
  friends: readonly WidgetFriend[];
  pending: number;
}

interface FriendFacesProps extends FriendsViewProps {
  userId: string;
  isMe: boolean;
  onOpenList: () => void;
}

function FriendFaces({
  total,
  online,
  friends,
  pending,
  userId,
  isMe,
  onOpenList,
}: Readonly<FriendFacesProps>) {
  const tip = useTip();
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const [facesRef, { width }] = useElementSize<HTMLDivElement>();
  const fitting = width ? fitFaces(total, width, formatNumber) : MAX_FACES;
  const faces = friends.slice(0, fitting);
  const waiting = Math.min(pending, fitting - faces.length);
  const rest = total - faces.length - waiting;

  return (
    <>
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
            onClick={onOpenList}
            aria-label={t("widget_friends_more", { count: rest })}
            {...tip({
              kind: "friends",
              userId,
              isMe,
              count: rest,
              shownIds: faces.map((friend) => friend.id),
            })}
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
    </>
  );
}

function FriendRows({
  friends,
  pending,
  columns,
  rows,
}: Readonly<
  Pick<FriendsViewProps, "friends" | "pending"> & {
    columns: number;
    rows: number;
  }
>) {
  const slots = columns * rows;
  const shown = friends.slice(0, slots);
  const waiting = Math.min(pending, slots - shown.length);
  const isFull = shown.length + waiting > slots - columns;

  return (
    <div
      className={cn("friends__rows", { "friends__rows--full": isFull })}
      style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}
    >
      {shown.map((friend) => (
        <FriendRow key={friend.id} friend={friend} hasTip />
      ))}
      {Array.from({ length: waiting }, (_, index) => (
        <FriendRowPlaceholder key={index} />
      ))}
    </div>
  );
}

export function FriendsWidget({
  widgetId,
  settings,
  size,
  savedWidth = size.w,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { userProfile, isMe } = useContext(userProfileContext);
  const [isListOpen, setIsListOpen] = useState(false);
  const isNarrow = useNarrow();
  const isSmall = savedWidth === 1 && size.h === 1;
  const columns = size.w > 1 && !isNarrow ? 2 : 1;
  const rows = rowsIn(size.h, isNarrow);
  const { total, online, friends, pending } = useWidgetFriends(
    widgetId,
    settings,
    isSmall ? MAX_FACES : columns * rows
  );
  const label = t("widget_friends_name");

  if (total === 0 && friends.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_friends_empty")} />;
  }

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
        {isSmall ? (
          <FriendFaces
            total={total}
            online={online}
            friends={friends}
            pending={pending}
            userId={userProfile?.id ?? ""}
            isMe={isMe}
            onOpenList={openList}
          />
        ) : (
          <FriendRows
            friends={friends}
            pending={pending}
            columns={columns}
            rows={rows}
          />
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

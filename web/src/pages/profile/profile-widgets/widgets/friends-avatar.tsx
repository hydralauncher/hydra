import { useState } from "react";
import cn from "classnames";
import type { WidgetFriend } from "./friends-api";
import "./friends-avatar.scss";

const TONES = [
  "#3b4a63",
  "#5a3d4e",
  "#3f5648",
  "#5b4a34",
  "#4b4163",
  "#35545c",
];

const toneOf = (id: string) =>
  TONES[
    [...id].reduce((sum, letter) => sum + (letter.codePointAt(0) ?? 0), 0) %
      TONES.length
  ];

const graphemes =
  typeof Intl.Segmenter === "function"
    ? new Intl.Segmenter(undefined, { granularity: "grapheme" })
    : null;

const firstCharacter = (text: string) =>
  graphemes
    ? graphemes.segment(text).containing(0)?.segment
    : Array.from(text)[0];

const initialOf = (name: string) =>
  (firstCharacter(name.trim()) ?? "?").toLocaleUpperCase();

interface FriendAvatarProps {
  friend: Pick<
    WidgetFriend,
    "id" | "displayName" | "profileImageUrl" | "isOnline"
  >;
  hasStatus?: boolean;
}

export function FriendAvatar({
  friend,
  hasStatus = true,
}: Readonly<FriendAvatarProps>) {
  const [failedUrl, setFailedUrl] = useState<string | null>(null);
  const url = friend.profileImageUrl;
  const isShown = Boolean(url) && url !== failedUrl;

  return (
    <span className="friends-avatar" aria-hidden="true">
      {isShown && url ? (
        <img
          src={url}
          alt=""
          loading="lazy"
          draggable={false}
          onError={() => setFailedUrl(url)}
        />
      ) : (
        <span
          className="friends-avatar__initial"
          style={{ background: toneOf(friend.id) }}
        >
          {initialOf(friend.displayName)}
        </span>
      )}
      {hasStatus && friend.isOnline !== undefined && (
        <i
          className={cn("friends-avatar__status", {
            "friends-avatar__status--online": friend.isOnline,
          })}
        />
      )}
    </span>
  );
}

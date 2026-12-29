import { useEffect, useState } from "react";
import { logger } from "@renderer/logger";
import {
  onlineFirst,
  requestFriends,
  requestOwnFriends,
  type WidgetFriend,
} from "./friends-api";

const PREVIEW_AGE_MS = 60_000;
const VISITOR_PREVIEW_TAKE = 20;

interface Preview {
  at: number;
  request: Promise<WidgetFriend[]>;
}

const previews = new Map<string, Preview>();

function loadPreview(userId: string, isMe: boolean, wanted: number) {
  const key = `${userId}:${isMe}:${wanted}`;
  const known = previews.get(key);
  if (known && Date.now() - known.at < PREVIEW_AGE_MS) return known.request;
  const page = isMe
    ? requestOwnFriends(userId, wanted)
    : requestFriends({ userId, isMe, skip: 0, take: VISITOR_PREVIEW_TAKE });
  const request = page.then(({ friends }) => onlineFirst(friends));
  previews.set(key, { at: Date.now(), request });
  request.catch(() => previews.delete(key));
  return request;
}

export function useFriendsPreview(
  userId: string,
  isMe: boolean,
  wanted: number
) {
  const [friends, setFriends] = useState<WidgetFriend[] | null>(null);
  const [hasFailed, setHasFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    loadPreview(userId, isMe, wanted)
      .then((loaded) => {
        if (!cancelled) setFriends(loaded);
      })
      .catch((error) => {
        logger.error("Failed to fetch the friends preview", error);
        if (!cancelled) setHasFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, isMe, wanted]);

  return { friends, hasFailed };
}

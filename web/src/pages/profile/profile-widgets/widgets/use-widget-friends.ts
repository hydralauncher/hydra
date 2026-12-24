import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { WidgetSettings } from "../layout/layout-document";
import {
  FRIENDS_PAGE_SIZE,
  applyPresence,
  joinFriends,
  onlineFirst,
  readFriends,
  requestFriends,
  withRecentPresence,
  type FriendsData,
  type WidgetFriend,
} from "./friends-api";
import { useWidgetSeed } from "./overview-seed";

const VISITOR_TAKE = 12;
const MAX_PAGES = 5;
const REFRESH_DELAY_MS = 2_000;

type KnownFriends = Omit<FriendsData, "friends"> & {
  friends: WidgetFriend[] | null;
};

interface WidgetFriends extends FriendsData {
  pending: number;
}

function readSeed(
  seed: Record<string, unknown> | null,
  isMe: boolean
): KnownFriends | null {
  if (!seed || typeof seed.total !== "number") return null;
  const online = isMe && typeof seed.online === "number" ? seed.online : null;
  if (!Array.isArray(seed.friends)) {
    return { total: seed.total, online, friends: null };
  }
  const friends = readFriends(seed.friends, isMe);
  const data = { total: seed.total, online, friends };
  return isMe ? withRecentPresence(data) : data;
}

const countOnline = (friends: readonly WidgetFriend[]) =>
  friends.filter((friend) => friend.isOnline).length;

async function requestOwnFriends(
  userId: string,
  wanted: number
): Promise<FriendsData> {
  const page = (index: number) =>
    requestFriends({
      userId,
      isMe: true,
      take: FRIENDS_PAGE_SIZE,
      skip: index * FRIENDS_PAGE_SIZE,
    });
  const data = await page(0);
  const wantedOnline = Math.min(wanted, data.online ?? 0);
  for (let index = 1; index < MAX_PAGES; index += 1) {
    if (index * FRIENDS_PAGE_SIZE >= data.total) break;
    if (countOnline(data.friends) >= wantedOnline) break;
    try {
      data.friends = joinFriends(data.friends, (await page(index)).friends);
    } catch (error) {
      logger.error("Failed to fetch more friends", error);
      break;
    }
  }
  return data;
}

export function useWidgetFriends(
  widgetId: string,
  settings: WidgetSettings,
  wanted: number
): WidgetFriends {
  const { userProfile, isMe } = useContext(userProfileContext);
  const userId = userProfile?.id;
  const key = `${userId}:${isMe}`;
  const seed = useWidgetSeed(widgetId, settings, "friends");
  const seeded = useMemo(() => readSeed(seed, isMe), [seed, isMe]);
  const onPage = useMemo(
    () => readFriends(userProfile?.friends ?? [], isMe),
    [userProfile, isMe]
  );
  const [loaded, setLoaded] = useState<{ key: string; data: KnownFriends }>();
  const [settledKey, setSettledKey] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);

  const known = loaded?.key === key ? loaded.data : seeded;
  const total = known?.total ?? userProfile?.totalFriends ?? 0;
  const listed = known?.friends ?? (isMe ? null : onPage);
  const expected = Math.min(wanted, total);
  const isMissing = !known || !listed || listed.length < expected;
  const isPending = isMissing && settledKey !== key;

  const latest = useRef({ known, wanted });
  latest.current = { known, wanted };
  const asked = useRef({ userProfile, revision });

  useEffect(() => {
    let timer: number | undefined;
    const refresh = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(
        () => setRevision((value) => value + 1),
        REFRESH_DELAY_MS
      );
    };
    const unsubscribeFriends = bridge.onFriendsUpdated(() =>
      setRevision((value) => value + 1)
    );
    const unsubscribePresence = bridge.onFriendPresence((presence) => {
      const { known: data } = latest.current;
      if (!isMe || !data?.friends) return;
      const { friends } = data;
      setLoaded({ key, data: applyPresence({ ...data, friends }, presence) });
      if (friends.length < data.total) refresh();
    });
    return () => {
      window.clearTimeout(timer);
      unsubscribeFriends();
      unsubscribePresence();
    };
  }, [key, isMe]);

  useEffect(() => {
    if (!userId) return;
    const isAnswered =
      asked.current.userProfile === userProfile &&
      asked.current.revision === revision;
    if (!isMissing && isAnswered) return;
    asked.current = { userProfile, revision };
    let cancelled = false;
    const request = isMe
      ? requestOwnFriends(userId, latest.current.wanted)
      : requestFriends({ userId, isMe, take: VISITOR_TAKE, skip: 0 });
    request
      .then((data) => {
        if (!cancelled) setLoaded({ key, data });
      })
      .catch((error) => logger.error("Failed to fetch friends", error))
      .finally(() => {
        if (!cancelled) setSettledKey(key);
      });
    return () => {
      cancelled = true;
    };
  }, [key, isMe, userId, userProfile, revision, isMissing]);

  const friends = useMemo(
    () => onlineFirst(listed ?? (isPending ? [] : onPage)).slice(0, wanted),
    [listed, isPending, onPage, wanted]
  );

  return {
    total,
    online: known?.online ?? null,
    friends,
    pending: isPending ? Math.max(0, expected - friends.length) : 0,
  };
}

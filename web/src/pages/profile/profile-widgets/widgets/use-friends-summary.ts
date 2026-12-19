import { useContext, useEffect, useRef, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { WidgetSettings } from "../layout/layout-document";
import { useWidgetSeed } from "./overview-seed";

const SUMMARY_TAKE = 5;

export interface FriendsSummary {
  total: number;
  online: number;
}

interface FriendsPage {
  totalFriends: number;
  onlineFriends?: number;
}

const seededSummary = (
  seed: Record<string, unknown> | null
): FriendsSummary | null =>
  seed && typeof seed.total === "number"
    ? {
        total: seed.total,
        online: typeof seed.online === "number" ? seed.online : 0,
      }
    : null;

export function useFriendsSummary(
  widgetId?: string,
  settings?: WidgetSettings
): FriendsSummary | null {
  const { userProfile, isMe } = useContext(userProfileContext);
  const userId = userProfile?.id;
  const seed = useWidgetSeed(widgetId, settings, "friends");
  const [summary, setSummary] = useState<FriendsSummary | null>(() =>
    seededSummary(seed)
  );
  const [revision, setRevision] = useState(0);
  const seededRef = useRef(
    seededSummary(seed) ? { userId, isMe, userProfile } : null
  );

  const lastUserRef = useRef(userId);
  useEffect(() => {
    if (lastUserRef.current === userId) return;
    lastUserRef.current = userId;
    seededRef.current = null;
    setSummary(null);
  }, [userId]);

  useEffect(() => {
    const refresh = () => setRevision((value) => value + 1);
    const unsubscribeFriends = bridge.onFriendsUpdated(refresh);
    const unsubscribePresence = bridge.onFriendPresence(refresh);
    return () => {
      unsubscribeFriends();
      unsubscribePresence();
    };
  }, []);

  useEffect(() => {
    if (!userId) return;
    const seeded = seededRef.current;
    if (
      seeded &&
      seeded.userId === userId &&
      seeded.isMe === isMe &&
      seeded.userProfile === userProfile &&
      revision === 0
    ) {
      return;
    }
    let cancelled = false;
    const path = isMe ? "/profile/friends" : `/users/${userId}/friends`;
    bridge.hydraApi
      .get<FriendsPage>(path, { params: { take: SUMMARY_TAKE, skip: 0 } })
      .then((page) => {
        if (cancelled || typeof page?.totalFriends !== "number") return;
        setSummary({
          total: page.totalFriends,
          online: page.onlineFriends ?? 0,
        });
      })
      .catch((error) => logger.error("Failed to fetch friends", error));
    return () => {
      cancelled = true;
    };
  }, [isMe, userId, userProfile, revision]);

  return summary;
}

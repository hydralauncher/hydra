import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";

const SUMMARY_TAKE = 5;

export interface FriendsSummary {
  total: number;
  online: number;
}

interface FriendsPage {
  totalFriends: number;
  onlineFriends?: number;
}

export function useFriendsSummary(): FriendsSummary | null {
  const { userProfile, isMe } = useContext(userProfileContext);
  const userId = userProfile?.id;
  const [summary, setSummary] = useState<FriendsSummary | null>(null);
  const [revision, setRevision] = useState(0);

  useEffect(() => {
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

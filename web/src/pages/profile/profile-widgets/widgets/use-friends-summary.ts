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

  useEffect(() => {
    if (!userId) return;
    let cancelled = false;
    const path = isMe ? "/profile/friends" : `/users/${userId}/friends`;
    setSummary(null);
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
  }, [isMe, userId]);

  return summary;
}

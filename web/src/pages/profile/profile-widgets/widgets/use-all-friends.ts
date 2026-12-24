import { useEffect, useRef, useState } from "react";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import {
  FRIENDS_PAGE_SIZE,
  applyPresence,
  joinFriends,
  requestFriends,
  type FriendsData,
} from "./friends-api";

type FriendsStatus = "loading" | "error" | "done";

export function useAllFriends(userId: string, isMe: boolean) {
  const [data, setData] = useState<FriendsData | null>(null);
  const [status, setStatus] = useState<FriendsStatus>("loading");
  const [attempt, setAttempt] = useState(0);
  const skip = useRef(0);

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;

    const loadRest = async () => {
      setStatus("loading");
      try {
        for (;;) {
          const page = await requestFriends({
            userId,
            isMe,
            skip: skip.current,
            take: FRIENDS_PAGE_SIZE,
            signal,
          });
          if (signal.aborted) return;
          skip.current += FRIENDS_PAGE_SIZE;
          setData((current) => ({
            ...page,
            friends: joinFriends(current?.friends ?? [], page.friends),
          }));
          if (skip.current >= page.total) break;
        }
        setStatus("done");
      } catch (error) {
        if (signal.aborted) return;
        logger.error("Failed to fetch friends", error);
        setStatus("error");
      }
    };

    void loadRest();
    return () => controller.abort();
  }, [userId, isMe, attempt]);

  useEffect(() => {
    if (!isMe) return undefined;
    return bridge.onFriendPresence((presence) =>
      setData((current) => current && applyPresence(current, presence))
    );
  }, [isMe]);

  return { data, status, retry: () => setAttempt((value) => value + 1) };
}

import { useCallback, useEffect, useRef, useState } from "react";

import { setFriendRequests } from "@renderer/features";
import { useAppDispatch, useUserDetails } from "@renderer/hooks";
import { fetchAllProfileFriends, PROFILE_FRIENDS_PATH } from "@shared";
import type { ChatUnreadState, ProfileFriends, UserFriend } from "@types";

import { bridge } from "@renderer/platform";

/**
 * The friends list, friend requests and unread counts, kept live from the
 * realtime events.
 */
export function useFriendsData() {
  const dispatch = useAppDispatch();
  const { friendRequests, fetchFriendRequests, updateFriendRequestState } =
    useUserDetails();

  const [friends, setFriends] = useState<UserFriend[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [chatUnread, setChatUnread] = useState<ChatUnreadState>({
    totalUnread: 0,
    byFriend: {},
  });

  // Presence bursts fire overlapping refetches; only the latest one may
  // write, so a slow, older response can't roll the list back.
  const requestIdRef = useRef(0);

  const fetchFriends = useCallback(async () => {
    const requestId = ++requestIdRef.current;

    try {
      const response = await fetchAllProfileFriends((take, skip) =>
        bridge.hydraApi.get<ProfileFriends>(PROFILE_FRIENDS_PATH, {
          params: { take, skip },
        })
      );
      if (requestId === requestIdRef.current) setFriends(response.friends);
    } catch {
      // The next update retries.
    } finally {
      setIsLoading(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;

    // Paint the prefetched list first, then revalidate.
    void bridge
      .getFriendsSnapshot()
      .catch(() => null)
      .then((snapshot) => {
        if (cancelled) return;

        if (snapshot) {
          setFriends(snapshot.friends);
          dispatch(setFriendRequests(snapshot.friendRequests));
          setIsLoading(false);
        }

        void fetchFriends();
        void fetchFriendRequests();
      });

    return () => {
      cancelled = true;
    };
  }, [dispatch, fetchFriends, fetchFriendRequests]);

  useEffect(() => {
    let cancelled = false;

    bridge
      .getChatUnreadState()
      .then((state) => {
        if (!cancelled) setChatUnread(state);
      })
      .catch(() => {});

    const unsubscribeUnread = bridge.onChatUnreadUpdated(setChatUnread);
    const unsubscribeFriends = bridge.onFriendsUpdated(() => {
      void fetchFriends();
    });
    const unsubscribePresence = bridge.onFriendPresence(
      ({ friendId, isOnline }) => {
        setFriends((current) =>
          current.map((friend) =>
            friend.id === friendId ? { ...friend, isOnline } : friend
          )
        );
      }
    );
    const unsubscribeRequests = bridge.onSyncFriendRequests(() => {
      void fetchFriendRequests();
    });

    return () => {
      cancelled = true;
      unsubscribeUnread();
      unsubscribeFriends();
      unsubscribePresence();
      unsubscribeRequests();
    };
  }, [fetchFriends, fetchFriendRequests]);

  const acceptRequest = useCallback(
    (userId: string) =>
      updateFriendRequestState(userId, "ACCEPTED")
        .then(() => fetchFriends())
        .catch(() => {}),
    [updateFriendRequestState, fetchFriends]
  );

  const refuseRequest = useCallback(
    (userId: string) =>
      updateFriendRequestState(userId, "REFUSED").catch(() => {}),
    [updateFriendRequestState]
  );

  return {
    friends,
    isLoading,
    chatUnread,
    friendRequests,
    fetchFriends,
    acceptRequest,
    refuseRequest,
  };
}

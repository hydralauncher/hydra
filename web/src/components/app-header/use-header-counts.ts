import { useCallback, useEffect, useRef, useState } from "react";
import { useDispatch } from "react-redux";

import { useUserDetails } from "@renderer/hooks";
import { setFriendRequestCount } from "@renderer/features/user-details-slice";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type {
  ChatUnreadState,
  NotificationCountResponse,
  NotificationsChangedDetail,
  ProfileFriends,
} from "@types";

export interface HeaderCounts {
  notifications: number;
  onlineFriends: number;
  unreadChat: number;
}

/**
 * Unread notifications (local + API), online friends and unread chat
 * messages, kept live from the realtime events. The header shows them on
 * its buttons instead of inside a menu.
 */
export function useHeaderCounts(): HeaderCounts {
  const dispatch = useDispatch();
  const { userDetails } = useUserDetails();

  const [notifications, setNotifications] = useState(0);
  const [onlineFriends, setOnlineFriends] = useState(0);
  const [unreadChat, setUnreadChat] = useState(0);

  const apiNotificationCountRef = useRef(0);
  const hasFetchedInitialCount = useRef(false);
  const onlineFriendsRequestIdRef = useRef(0);

  const fetchLocalNotificationCount = useCallback(async () => {
    try {
      const localCount = await bridge.getLocalNotificationsCount();
      setNotifications(localCount + apiNotificationCountRef.current);
    } catch (error) {
      logger.error("Failed to fetch local notification count", error);
    }
  }, []);

  const fetchApiNotificationCount = useCallback(async () => {
    try {
      const response = await bridge.hydraApi.get<NotificationCountResponse>(
        "/profile/notifications/count",
        { needsAuth: true }
      );
      apiNotificationCountRef.current = response.count;
    } catch {
      // The local count still shows.
    }
    void fetchLocalNotificationCount();
  }, [fetchLocalNotificationCount]);

  useEffect(() => {
    void fetchLocalNotificationCount();
  }, [fetchLocalNotificationCount]);

  useEffect(() => {
    if (userDetails && !hasFetchedInitialCount.current) {
      hasFetchedInitialCount.current = true;
      void fetchApiNotificationCount();
    } else if (!userDetails) {
      hasFetchedInitialCount.current = false;
      apiNotificationCountRef.current = 0;
      void fetchLocalNotificationCount();
    }
  }, [userDetails, fetchApiNotificationCount, fetchLocalNotificationCount]);

  useEffect(
    () => bridge.onLocalNotificationCreated(fetchLocalNotificationCount),
    [fetchLocalNotificationCount]
  );

  useEffect(() => {
    const handleNotificationsChange = (event: Event) => {
      const detail = (event as CustomEvent<NotificationsChangedDetail>).detail;

      if (detail?.resetApiUnread) {
        apiNotificationCountRef.current = 0;
      } else if (typeof detail?.apiUnreadDelta === "number") {
        apiNotificationCountRef.current = Math.max(
          0,
          apiNotificationCountRef.current + detail.apiUnreadDelta
        );
      }

      void fetchLocalNotificationCount();
    };

    window.addEventListener("notificationsChanged", handleNotificationsChange);
    return () =>
      window.removeEventListener(
        "notificationsChanged",
        handleNotificationsChange
      );
  }, [fetchLocalNotificationCount]);

  useEffect(
    () =>
      bridge.onSyncNotificationCount((notification) => {
        apiNotificationCountRef.current = notification.notificationCount;
        void fetchLocalNotificationCount();
      }),
    [fetchLocalNotificationCount]
  );

  const updateOnlineFriends = useCallback(async () => {
    // Presence bursts fire overlapping refetches; only the latest may write.
    const requestId = ++onlineFriendsRequestIdRef.current;

    if (!userDetails) {
      setOnlineFriends(0);
      return;
    }

    try {
      const response = await bridge.hydraApi.get<ProfileFriends>(
        "/profile/friends",
        { params: { take: 5, skip: 0 } }
      );
      if (requestId === onlineFriendsRequestIdRef.current) {
        setOnlineFriends(response.onlineFriends);
      }
    } catch {
      // Keep the last count through transient errors.
    }
  }, [userDetails]);

  useEffect(() => {
    void updateOnlineFriends();

    const unsubscribeFriends = bridge.onFriendsUpdated(() => {
      void updateOnlineFriends();
    });
    const unsubscribePresence = bridge.onFriendPresence(() => {
      void updateOnlineFriends();
    });

    return () => {
      unsubscribeFriends();
      unsubscribePresence();
    };
  }, [updateOnlineFriends]);

  useEffect(
    () =>
      bridge.onSyncFriendRequests((result) => {
        dispatch(setFriendRequestCount(result.friendRequestCount));
      }),
    [dispatch]
  );

  useEffect(() => {
    if (!userDetails) {
      setUnreadChat(0);
      return;
    }

    let cancelled = false;
    const applyState = (state: ChatUnreadState) => {
      if (!cancelled) setUnreadChat(state.totalUnread);
    };

    bridge
      .getChatUnreadState()
      .then(applyState)
      .catch(() => {});
    const unsubscribe = bridge.onChatUnreadUpdated(applyState);

    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, [userDetails]);

  return { notifications, onlineFriends, unreadChat };
}

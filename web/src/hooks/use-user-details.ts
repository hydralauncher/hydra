import { useCallback, useMemo } from "react";
import { useAppDispatch, useAppSelector } from "./redux";
import {
  setProfileBackground,
  setUserDetails,
  setFriendRequests,
  clearCollections,
} from "@renderer/features";
import type {
  FriendRequestAction,
  UpdateProfileRequest,
  UserDetails,
  FriendRequest,
} from "@types";

import { bridge } from "@renderer/platform";
export function useUserDetails() {
  const dispatch = useAppDispatch();

  const { userDetails, profileBackground, friendRequests, friendRequestCount } =
    useAppSelector((state) => state.userDetails);

  const clearUserDetails = useCallback(async () => {
    dispatch(setUserDetails(null));
    dispatch(setProfileBackground(null));
    dispatch(clearCollections());

    globalThis.window.localStorage.removeItem("userDetails");
    window["userDetails"] = null;
  }, [dispatch]);

  const signOut = useCallback(async () => {
    try {
      await bridge.signOut();
    } finally {
      clearUserDetails();
    }
  }, [clearUserDetails]);

  const updateUserDetails = useCallback(
    async (userDetails: UserDetails) => {
      dispatch(setUserDetails(userDetails));
      globalThis.window.localStorage.setItem(
        "userDetails",
        JSON.stringify(userDetails)
      );
    },
    [dispatch]
  );

  const fetchUserDetails = useCallback(async () => {
    return bridge.getMe().then((userDetails) => {
      if (userDetails == null) {
        clearUserDetails();
      }

      window["userDetails"] = userDetails;

      return userDetails;
    });
  }, [clearUserDetails]);

  const patchUser = useCallback(
    async (values: UpdateProfileRequest) => {
      const response = await bridge.updateProfile(values);
      return updateUserDetails({
        ...response,
        username: userDetails?.username || "",
        subscription: userDetails?.subscription || null,
        // only /profile/me sends it: keep it, or the two-factor group hides
        twoFactor: userDetails?.twoFactor,
        workwondersJwt: userDetails?.workwondersJwt || "",
        karma: userDetails?.karma || 0,
        allowCloudGifts:
          response.allowCloudGifts ?? userDetails?.allowCloudGifts ?? true,
        showAdultGames: response.showAdultGames ?? userDetails?.showAdultGames,
      });
    },
    [
      updateUserDetails,
      userDetails?.username,
      userDetails?.subscription,
      userDetails?.twoFactor,
      userDetails?.workwondersJwt,
      userDetails?.karma,
      userDetails?.allowCloudGifts,
      userDetails?.showAdultGames,
    ]
  );

  const fetchFriendRequests = useCallback(async () => {
    return bridge.hydraApi
      .get<FriendRequest[]>("/profile/friend-requests")
      .then((friendRequests) => {
        dispatch(setFriendRequests(friendRequests));
        return friendRequests;
      })
      .catch(() => null);
  }, [dispatch]);

  // After a local accept/refuse/cancel/send, the API has already mutated the
  // request server-side but only the *other* user gets a WS push. Fan the new
  // state out to every app window (main, big picture, friends) so their request
  // badges and notification lists refresh without a manual reload.
  const broadcastFriendRequestSync = useCallback(
    (requests: FriendRequest[] | null) => {
      if (!requests) return;

      const receivedCount = requests.filter(
        (request) => request.type === "RECEIVED"
      ).length;

      const { syncFriendRequests } = bridge;
      if (typeof syncFriendRequests !== "function") return;

      syncFriendRequests(receivedCount).catch(() => {});
    },
    []
  );

  const sendFriendRequest = useCallback(
    async (userId: string) => {
      return bridge.hydraApi
        .post("/profile/friend-requests", {
          data: { friendCode: userId },
        })
        .then(() => fetchFriendRequests())
        .then(broadcastFriendRequestSync);
    },
    [fetchFriendRequests, broadcastFriendRequestSync]
  );

  const updateFriendRequestState = useCallback(
    async (userId: string, action: FriendRequestAction) => {
      if (action === "CANCEL") {
        return bridge.hydraApi
          .delete(`/profile/friend-requests/${userId}`)
          .then(() => fetchFriendRequests())
          .then(broadcastFriendRequestSync);
      }

      return bridge.hydraApi
        .patch(`/profile/friend-requests/${userId}`, {
          data: {
            requestState: action,
          },
        })
        .then(() => fetchFriendRequests())
        .then(broadcastFriendRequestSync);
    },
    [fetchFriendRequests, broadcastFriendRequestSync]
  );

  const undoFriendship = (userId: string) =>
    bridge.hydraApi.delete(`/profile/friend-requests/${userId}`);

  const blockUser = (userId: string) =>
    bridge.hydraApi.post(`/users/${userId}/block`);

  const unblockUser = (userId: string) =>
    bridge.hydraApi.post(`/users/${userId}/unblock`);

  const hasActiveSubscription = useMemo(() => {
    const expiresAt = new Date(userDetails?.subscription?.expiresAt ?? 0);
    return expiresAt > new Date();
  }, [userDetails]);

  return {
    userDetails,
    profileBackground,
    friendRequests,
    friendRequestCount,
    hasActiveSubscription,
    fetchUserDetails,
    signOut,
    clearUserDetails,
    updateUserDetails,
    patchUser,
    sendFriendRequest,
    fetchFriendRequests,
    updateFriendRequestState,
    blockUser,
    unblockUser,
    undoFriendship,
  };
}

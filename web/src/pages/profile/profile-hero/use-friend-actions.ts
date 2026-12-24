import { useCallback, useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { userProfileContext } from "@renderer/context";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { getAddFriendErrorKey } from "@renderer/pages/friends-window/add-friend-errors";
import { bridge } from "@renderer/platform";
import { AuthPage } from "@shared";
import type { FriendRequestAction } from "@types";

export type FriendAction =
  FriendRequestAction | ("BLOCK" | "UNDO_FRIENDSHIP" | "SEND");

export function useFriendActions() {
  const [isPerformingAction, setIsPerformingAction] = useState(false);
  const { getUserProfile, isProfileOpen, userProfile } =
    useContext(userProfileContext);
  const {
    updateFriendRequestState,
    sendFriendRequest,
    undoFriendship,
    blockUser,
    userDetails,
  } = useUserDetails();
  const navigate = useNavigate();
  const { t } = useTranslation("user_profile");
  const { showSuccessToast, showErrorToast } = useToast();

  useEffect(() => {
    setIsPerformingAction(false);
  }, [userProfile?.id]);

  const handleFriendAction = useCallback(
    async (userId: string, action: FriendAction) => {
      if (!userProfile) return;

      if (!userDetails) {
        void bridge.openAuthWindow(AuthPage.SignIn);
        return;
      }

      setIsPerformingAction(true);

      try {
        if (action === "UNDO_FRIENDSHIP") {
          await undoFriendship(userId).then(getUserProfile);
          return;
        }

        if (action === "BLOCK") {
          await blockUser(userId).then(() => {
            showSuccessToast(t("user_blocked_successfully"));
            if (isProfileOpen()) navigate(-1);
          });

          return;
        }

        if (action === "SEND") {
          await sendFriendRequest(userProfile.id).then(getUserProfile);
          return;
        }

        await updateFriendRequestState(userId, action).then(getUserProfile);
      } catch (err) {
        // Already friends or a pending request: not failures.
        if (!getAddFriendErrorKey(err)) {
          logger.error("Failed to update friendship", err);
        }
        showErrorToast(t("try_again"));
      } finally {
        if (isProfileOpen()) setIsPerformingAction(false);
      }
    },
    [
      undoFriendship,
      blockUser,
      sendFriendRequest,
      updateFriendRequestState,
      t,
      showErrorToast,
      getUserProfile,
      isProfileOpen,
      navigate,
      showSuccessToast,
      userProfile,
      userDetails,
    ]
  );

  return { isPerformingAction, setIsPerformingAction, handleFriendAction };
}

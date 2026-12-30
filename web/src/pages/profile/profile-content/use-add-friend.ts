import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { getAddFriendErrorKey } from "@renderer/pages/friends-window/add-friend-errors";
import { bridge } from "@renderer/platform";
import { AuthPage, buildProfilePath } from "@shared";

const FRIEND_CODE_LENGTH = 8;

export function useAddFriend(isOpen: boolean, onClose: () => void) {
  const { t } = useTranslation("user_profile");
  const navigate = useNavigate();

  const [friendCode, setFriendCode] = useState("");
  const [isAddingFriend, setIsAddingFriend] = useState(false);

  const {
    sendFriendRequest,
    updateFriendRequestState,
    friendRequests,
    fetchFriendRequests,
    userDetails,
  } = useUserDetails();

  const { showSuccessToast, showErrorToast } = useToast();

  const copyMyCode = () => {
    if (userDetails?.id) {
      bridge.clipboard.writeText(userDetails.id);
      showSuccessToast(t("friend_code_copied"));
    }
  };

  useEffect(() => {
    if (isOpen) {
      setFriendCode("");
    }

    if (isOpen && userDetails) {
      fetchFriendRequests();
    }
  }, [isOpen, fetchFriendRequests, userDetails]);

  const changeFriendCode = (value: string) =>
    setFriendCode(value.trim().slice(0, FRIEND_CODE_LENGTH));

  const validateFriendCode = (callback: () => void) => {
    if (friendCode.length === FRIEND_CODE_LENGTH) {
      return callback();
    }

    showErrorToast(t("friend_code_length_error"));
  };

  const sendRequest = () => {
    if (!userDetails) {
      bridge.openAuthWindow(AuthPage.SignIn);
      return;
    }

    setIsAddingFriend(true);
    sendFriendRequest(friendCode)
      .then(() => {
        setFriendCode("");
        showSuccessToast(t("request_sent"));
      })
      .catch((error) => {
        // Already friends, a pending request or an unknown code: not failures.
        if (!getAddFriendErrorKey(error)) {
          logger.error("Failed to send friend request", error);
        }
        showErrorToast(t("error_adding_friend"));
      })
      .finally(() => {
        setIsAddingFriend(false);
      });
  };

  const seeProfile = () => {
    if (friendCode.length === FRIEND_CODE_LENGTH) {
      onClose();
      navigate(buildProfilePath(friendCode));
    }
  };

  const cancelRequest = (userId: string) => {
    if (!userDetails) {
      bridge.openAuthWindow(AuthPage.SignIn);
      return;
    }

    updateFriendRequestState(userId, "CANCEL").catch((error) => {
      logger.error("Failed to cancel friend request", error);
      showErrorToast(t("try_again"));
    });
  };

  const sentRequests = friendRequests.filter((req) => req.type === "SENT");
  const currentRequest =
    friendCode.length === FRIEND_CODE_LENGTH
      ? sentRequests.find((req) => req.id === friendCode)
      : null;

  return {
    myCode: userDetails?.id ?? null,
    friendCode,
    isAddingFriend,
    isPending: Boolean(currentRequest),
    sentRequests,
    changeFriendCode,
    copyMyCode,
    addFriend: () => validateFriendCode(sendRequest),
    seeProfile: () => validateFriendCode(seeProfile),
    cancelRequest,
  };
}

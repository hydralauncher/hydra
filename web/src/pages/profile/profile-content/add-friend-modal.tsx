import { Avatar, Button, Modal, TextField } from "@renderer/components";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { getAddFriendErrorKey } from "@renderer/pages/friends-window/add-friend-errors";
import { useState, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { CopyIcon } from "@primer/octicons-react";
import { AuthPage, buildProfilePath } from "@shared";
import { isPlainLeftClick } from "../is-plain-left-click";
import "./add-friend-modal.scss";

import { bridge } from "@renderer/platform";
interface AddFriendModalProps {
  readonly visible: boolean;
  readonly onClose: () => void;
}

export function AddFriendModal({ visible, onClose }: AddFriendModalProps) {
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

  const copyMyFriendCode = () => {
    if (userDetails?.id) {
      bridge.clipboard.writeText(userDetails.id);
      showSuccessToast(t("friend_code_copied"));
    }
  };

  useEffect(() => {
    if (visible) {
      setFriendCode("");
    }

    if (visible && userDetails) {
      fetchFriendRequests();
    }
  }, [visible, fetchFriendRequests, userDetails]);

  const handleChangeFriendCode = (e: React.ChangeEvent<HTMLInputElement>) => {
    const code = e.target.value.trim().slice(0, 8);
    setFriendCode(code);
  };

  const validateFriendCode = (callback: () => void) => {
    if (friendCode.length === 8) {
      return callback();
    }

    showErrorToast(t("friend_code_length_error"));
  };

  const handleClickAddFriend = () => {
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

  const handleClickSeeProfile = () => {
    if (friendCode.length === 8) {
      onClose();
      navigate(buildProfilePath(friendCode));
    }
  };

  // The request links navigate; a plain click also closes the modal.
  const handleClickRequest = (event: React.MouseEvent) => {
    if (isPlainLeftClick(event)) onClose();
  };

  const handleCancelFriendRequest = (userId: string) => {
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
    friendCode.length === 8
      ? sentRequests.find((req) => req.id === friendCode)
      : null;

  return (
    <Modal visible={visible} title={t("add_friends")} onClose={onClose}>
      <div className="add-friend-modal">
        {userDetails?.id && (
          <div className="add-friend-modal__my-code">
            <span className="add-friend-modal__my-code-label">
              {t("your_friend_code")}
            </span>
            <span className="add-friend-modal__my-code-value">
              {userDetails.id}
            </span>
            <button
              data-track="profile_copy_code"
              onClick={copyMyFriendCode}
              type="button"
              className="add-friend-modal__copy-icon-button"
              title={t("copy_friend_code")}
            >
              <CopyIcon size={16} />
            </button>
          </div>
        )}

        <div className="add-friend-modal__actions">
          <TextField
            label={t("friend_code")}
            value={friendCode}
            containerProps={{ style: { flex: 1 } }}
            onChange={handleChangeFriendCode}
          />
          <Button
            data-track="friend_request_send"
            disabled={isAddingFriend}
            type="button"
            className="add-friend-modal__button"
            onClick={() => validateFriendCode(handleClickAddFriend)}
          >
            {isAddingFriend ? t("sending") : t("add")}
          </Button>
          <Button
            data-track="friend_profile"
            theme="outline"
            onClick={() => validateFriendCode(handleClickSeeProfile)}
            disabled={isAddingFriend}
            className="add-friend-modal__button"
            type="button"
          >
            {t("see_profile")}
          </Button>
        </div>
        {currentRequest && (
          <div className="add-friend-modal__pending-status">{t("pending")}</div>
        )}

        {sentRequests.length > 0 && (
          <div className="add-friend-modal__pending-container">
            <h3>{t("pending")}</h3>
            <div className="add-friend-modal__pending-list">
              {sentRequests.map((request) => (
                <div key={request.id} className="add-friend-modal__friend-item">
                  <Link
                    to={buildProfilePath(request.id)}
                    className="add-friend-modal__friend-link"
                    onClick={handleClickRequest}
                  >
                    <Avatar src={request.profileImageUrl} alt="" size={40} />
                    <span className="add-friend-modal__friend-name">
                      {request.displayName}
                    </span>
                  </Link>
                  <Button
                    data-track="friend_request_cancel"
                    theme="outline"
                    onClick={() => handleCancelFriendRequest(request.id)}
                    type="button"
                  >
                    {t("cancel_request")}
                  </Button>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </Modal>
  );
}

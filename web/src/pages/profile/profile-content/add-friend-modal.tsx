import { Avatar, Button, Modal, TextField } from "@renderer/components";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { CopyIcon } from "@primer/octicons-react";
import { buildProfilePath } from "@shared";
import { isPlainLeftClick } from "../is-plain-left-click";
import { useAddFriend } from "./use-add-friend";
import "./add-friend-modal.scss";

interface AddFriendModalProps {
  readonly visible: boolean;
  readonly onClose: () => void;
}

export function AddFriendModal({ visible, onClose }: AddFriendModalProps) {
  const { t } = useTranslation("user_profile");
  const {
    myCode,
    friendCode,
    isAddingFriend,
    isPending,
    sentRequests,
    changeFriendCode,
    copyMyCode,
    addFriend,
    seeProfile,
    cancelRequest,
  } = useAddFriend(visible, onClose);

  // The request links navigate; a plain click also closes the modal.
  const handleClickRequest = (event: React.MouseEvent) => {
    if (isPlainLeftClick(event)) onClose();
  };

  return (
    <Modal visible={visible} title={t("add_friends")} onClose={onClose}>
      <div className="add-friend-modal">
        {myCode && (
          <div className="add-friend-modal__my-code">
            <span className="add-friend-modal__my-code-label">
              {t("your_friend_code")}
            </span>
            <span className="add-friend-modal__my-code-value">{myCode}</span>
            <button
              data-track="profile_copy_code"
              onClick={copyMyCode}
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
            onChange={(event) => changeFriendCode(event.target.value)}
          />
          <Button
            data-track="friend_request_send"
            disabled={isAddingFriend}
            type="button"
            className="add-friend-modal__button"
            onClick={addFriend}
          >
            {isAddingFriend ? t("sending") : t("add")}
          </Button>
          <Button
            data-track="friend_profile"
            theme="outline"
            onClick={seeProfile}
            disabled={isAddingFriend}
            className="add-friend-modal__button"
            type="button"
          >
            {t("see_profile")}
          </Button>
        </div>
        {isPending && (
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
                    onClick={() => cancelRequest(request.id)}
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

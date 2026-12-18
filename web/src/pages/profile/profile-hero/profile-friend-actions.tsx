import {
  BlockedIcon,
  CheckCircleFillIcon,
  PersonAddIcon,
  XCircleFillIcon,
  XCircleIcon,
} from "@primer/octicons-react";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components";
import type { UserProfile } from "@types";
import type { FriendAction } from "./use-friend-actions";

interface ProfileFriendActionsProps {
  userProfile: UserProfile;
  isPerformingAction: boolean;
  onFriendAction: (userId: string, action: FriendAction) => void;
  outlineClassName?: string;
}

export function ProfileFriendActions({
  userProfile,
  isPerformingAction,
  onFriendAction,
  outlineClassName,
}: Readonly<ProfileFriendActionsProps>) {
  const { t } = useTranslation("user_profile");

  if (userProfile.relation == null) {
    return (
      <>
        <Button
          data-track="friend_request_send"
          theme="outline"
          onClick={() => onFriendAction(userProfile.id, "SEND")}
          disabled={isPerformingAction}
          className={outlineClassName}
        >
          <PersonAddIcon />
          {t("add_friend")}
        </Button>

        <Button
          data-track="friend_block"
          theme="danger"
          onClick={() => onFriendAction(userProfile.id, "BLOCK")}
          disabled={isPerformingAction}
        >
          <BlockedIcon />
          {t("block_user")}
        </Button>
      </>
    );
  }

  if (userProfile.relation.status === "ACCEPTED") {
    return (
      <>
        <Button
          data-track="friend_remove"
          theme="danger"
          onClick={() => onFriendAction(userProfile.id, "UNDO_FRIENDSHIP")}
          disabled={isPerformingAction}
        >
          <XCircleIcon />
          {t("undo_friendship")}
        </Button>

        <Button
          data-track="friend_block"
          theme="danger"
          onClick={() => onFriendAction(userProfile.id, "BLOCK")}
          disabled={isPerformingAction}
        >
          <BlockedIcon />
          {t("block_user")}
        </Button>
      </>
    );
  }

  const { AId, BId } = userProfile.relation;

  if (BId === userProfile.id) {
    return (
      <Button
        data-track="friend_request_cancel"
        theme="outline"
        onClick={() => onFriendAction(BId, "CANCEL")}
        disabled={isPerformingAction}
        className={outlineClassName}
      >
        <XCircleFillIcon /> {t("cancel_request")}
      </Button>
    );
  }

  return (
    <>
      <Button
        data-track="friend_request_accept"
        theme="outline"
        onClick={() => onFriendAction(AId, "ACCEPTED")}
        disabled={isPerformingAction}
        className={outlineClassName}
      >
        <CheckCircleFillIcon /> {t("accept_request")}
      </Button>
      <Button
        data-track="friend_request_refuse"
        theme="danger"
        onClick={() => onFriendAction(AId, "REFUSED")}
        disabled={isPerformingAction}
      >
        <XCircleFillIcon /> {t("ignore_request")}
      </Button>
    </>
  );
}

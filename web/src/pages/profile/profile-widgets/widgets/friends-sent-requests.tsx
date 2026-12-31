import type { MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Button } from "@renderer/components";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { buildProfilePath } from "@shared";
import type { FriendRequest } from "@types";
import { FriendAvatar } from "./friends-avatar";

interface SentRequestsProps {
  requests: FriendRequest[];
  onVisit: (event: MouseEvent) => void;
}

export function SentRequests({
  requests,
  onVisit,
}: Readonly<SentRequestsProps>) {
  const { t } = useTranslation("user_profile");

  const { showErrorToast } = useToast();
  const { updateFriendRequestState } = useUserDetails();

  if (requests.length === 0) return null;

  const cancel = (userId: string) => {
    updateFriendRequestState(userId, "CANCEL").catch((error) => {
      logger.error("Failed to cancel friend request", error);
      showErrorToast(t("try_again"));
    });
  };

  return (
    <section>
      <h4 className="friends-dialog__group profile-dialog__heading">
        {t("pending")}
      </h4>
      {requests.map((request) => (
        <div key={request.id} className="friends-dialog__request">
          <Link
            to={buildProfilePath(request.id)}
            className="friends-row"
            draggable={false}
            onClick={onVisit}
          >
            <FriendAvatar
              friend={{ ...request, isOnline: false }}
              hasStatus={false}
            />
            <span className="friends-row__text">
              <b>{request.displayName}</b>
            </span>
          </Link>
          <Button
            type="button"
            theme="outline"
            size="small"
            data-track="friend_request_cancel"
            onClick={() => cancel(request.id)}
          >
            {t("cancel_request")}
          </Button>
        </div>
      ))}
    </section>
  );
}

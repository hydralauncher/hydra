import type { MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Button } from "@renderer/components";
import { buildProfilePath } from "@shared";
import type { FriendRequest } from "@types";
import { FriendAvatar } from "./friends-avatar";

interface SentRequestsProps {
  requests: FriendRequest[];
  onCancel: (userId: string) => void;
  onVisit: (event: MouseEvent) => void;
}

export function SentRequests({
  requests,
  onCancel,
  onVisit,
}: Readonly<SentRequestsProps>) {
  const { t } = useTranslation("user_profile");

  if (requests.length === 0) return null;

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
            onClick={() => onCancel(request.id)}
          >
            {t("cancel_request")}
          </Button>
        </div>
      ))}
    </section>
  );
}

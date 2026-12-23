import {
  BlockedIcon,
  CheckCircleFillIcon,
  CheckIcon,
  CommentIcon,
  PersonAddIcon,
  ReportIcon,
  XCircleFillIcon,
  XCircleIcon,
} from "@primer/octicons-react";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components";
import { bridge } from "@renderer/platform";
import type { UserProfile } from "@types";
import type { FriendAction } from "../profile-hero/use-friend-actions";
import { useReportProfile } from "../report-profile/report-profile";
import { ProfileMoreActions } from "./profile-more-actions";

interface ProfileVisitorActionsProps {
  userProfile: UserProfile;
  isLocked: boolean;
  isPerformingAction: boolean;
  isMessageLabelHidden: boolean;
  onFriendAction: (userId: string, action: FriendAction) => void;
}

export function ProfileVisitorActions({
  userProfile,
  isLocked,
  isPerformingAction,
  isMessageLabelHidden,
  onFriendAction,
}: Readonly<ProfileVisitorActionsProps>) {
  const { t } = useTranslation("user_profile");
  const { openReport, reportModal } = useReportProfile();
  const { relation } = userProfile;

  const isFriend = relation?.status === "ACCEPTED";
  const isIncoming =
    relation?.status === "PENDING" && relation.BId !== userProfile.id;
  const isOutgoing =
    relation?.status === "PENDING" && relation.BId === userProfile.id;

  const openChat = () =>
    void bridge.openChatWindow({
      id: userProfile.id,
      displayName: userProfile.displayName,
      profileImageUrl: userProfile.profileImageUrl,
      backgroundImageUrl: userProfile.backgroundImageUrl,
      currentGame: null,
    });

  return (
    <>
      {reportModal}

      {relation == null && (
        <Button
          data-track="friend_request_send"
          onClick={() => onFriendAction(userProfile.id, "SEND")}
          disabled={isPerformingAction}
        >
          <PersonAddIcon />
          {t("add_friend")}
        </Button>
      )}

      {isOutgoing && (
        <Button
          data-track="friend_request_cancel"
          theme="outline"
          className="profile-showcase-actions__button"
          onClick={() => onFriendAction(relation.BId, "CANCEL")}
          disabled={isPerformingAction}
          title={t("cancel_request")}
          aria-label={t("cancel_request")}
        >
          <CheckIcon />
          {t("request_sent")}
        </Button>
      )}

      {isIncoming && (
        <Button
          data-track="friend_request_accept"
          onClick={() => onFriendAction(relation.AId, "ACCEPTED")}
          disabled={isPerformingAction}
        >
          <CheckCircleFillIcon />
          {t("accept_request")}
        </Button>
      )}

      {isFriend && (
        <Button
          data-track="chat_open"
          theme="outline"
          className="profile-showcase-actions__button"
          onClick={openChat}
          title={isMessageLabelHidden ? t("send_message") : undefined}
          aria-label={t("send_message")}
        >
          <CommentIcon />
          <span className="profile-showcase-actions__label profile-showcase-actions__label--until-1">
            {t("send_message")}
          </span>
        </Button>
      )}

      <ProfileMoreActions
        isLocked={isLocked}
        disabled={isPerformingAction}
        trailingItems={[
          {
            label: t("undo_friendship"),
            icon: <XCircleIcon />,
            show: isFriend,
            track: "friend_remove",
            onClick: () => onFriendAction(userProfile.id, "UNDO_FRIENDSHIP"),
          },
          {
            label: t("ignore_request"),
            icon: <XCircleFillIcon />,
            show: isIncoming,
            track: "friend_request_refuse",
            onClick: () => onFriendAction(relation!.AId, "REFUSED"),
          },
          {
            label: t("block_user"),
            icon: <BlockedIcon />,
            danger: true,
            track: "friend_block",
            onClick: () => onFriendAction(userProfile.id, "BLOCK"),
          },
          {
            label: t("report_profile"),
            icon: <ReportIcon />,
            danger: true,
            onClick: openReport,
          },
        ]}
      />
    </>
  );
}

import {
  BlockedIcon,
  CheckCircleFillIcon,
  CommentIcon,
  KebabHorizontalIcon,
  PersonAddIcon,
  ReportIcon,
  XCircleFillIcon,
  XCircleIcon,
} from "@primer/octicons-react";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components";
import { DropdownMenu } from "@renderer/components/dropdown-menu/dropdown-menu";
import { bridge } from "@renderer/platform";
import type { UserProfile } from "@types";
import type { FriendAction } from "../profile-hero/use-friend-actions";
import { useReportProfile } from "../report-profile/report-profile";

interface ProfileVisitorActionsProps {
  userProfile: UserProfile;
  isPerformingAction: boolean;
  onFriendAction: (userId: string, action: FriendAction) => void;
}

export function ProfileVisitorActions({
  userProfile,
  isPerformingAction,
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
        >
          <XCircleFillIcon />
          {t("cancel_request")}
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
        >
          <CommentIcon />
          {t("send_message")}
        </Button>
      )}

      <DropdownMenu
        align="end"
        title={t("profile_more_actions")}
        items={[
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
      >
        <Button
          theme="outline"
          className="profile-showcase-actions__button profile-showcase-actions__more"
          aria-label={t("profile_more_actions")}
          disabled={isPerformingAction}
        >
          <KebabHorizontalIcon />
        </Button>
      </DropdownMenu>
    </>
  );
}

import { useContext, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useParams } from "react-router";
import { PencilIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import type { DropdownMenuItem } from "@renderer/components/dropdown-menu/dropdown-menu";
import { userProfileContext } from "@renderer/context";
import { buildProfilePath } from "@shared";
import { focusIfLost } from "../focus-if-lost";
import { preloadEditSounds } from "../profile-widgets/canvas/edit-sound-player";
import { ProfileMoreActions } from "./profile-more-actions";

interface ProfileOwnerButtonsProps {
  isEditing: boolean;
  isLabelHidden: boolean;
  isRewardAnchor: boolean;
  leadingItems?: DropdownMenuItem[];
  onEdit: () => void;
}

export function ProfileOwnerButtons({
  isEditing,
  isLabelHidden,
  isRewardAnchor,
  leadingItems,
  onEdit,
}: Readonly<ProfileOwnerButtonsProps>) {
  const { isMe } = useContext(userProfileContext);
  const { t } = useTranslation("user_profile");
  const navigate = useNavigate();

  const { userId: routeUserId, tab: routeTab } = useParams();
  const editRequested = routeTab === "edit";

  useEffect(() => {
    if (!editRequested || !isMe || !routeUserId) return;
    onEdit();
    navigate(buildProfilePath(routeUserId), { replace: true });
  }, [editRequested, isMe, navigate, onEdit, routeUserId]);

  const editButtonRef = useRef<HTMLButtonElement>(null);
  const wasEditingRef = useRef(false);
  useEffect(() => {
    const wasClosed = wasEditingRef.current && !isEditing;
    wasEditingRef.current = isEditing;
    if (wasClosed) focusIfLost(editButtonRef.current);
  }, [isEditing]);

  return (
    <>
      <Button
        ref={editButtonRef}
        data-track="profile_edit"
        data-widgets-toggle=""
        theme="outline"
        onPointerEnter={preloadEditSounds}
        onClick={onEdit}
        className="profile-showcase-actions__button"
        title={isLabelHidden ? t("edit_profile") : undefined}
        aria-label={t("edit_profile")}
      >
        <PencilIcon />
        <span className="profile-showcase-actions__label profile-showcase-actions__label--until-2">
          {t("edit_profile")}
        </span>
      </Button>

      <ProfileMoreActions
        isLocked={false}
        isRewardAnchor={isRewardAnchor}
        leadingItems={leadingItems}
      />
    </>
  );
}

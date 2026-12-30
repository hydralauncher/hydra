import { useContext, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useParams } from "react-router";
import { PencilIcon } from "@primer/octicons-react";
import { ShoppingCart } from "lucide-react";
import { Button } from "@renderer/components";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { userProfileContext } from "@renderer/context";
import { buildProfilePath } from "@shared";
import { focusIfLost } from "../focus-if-lost";
import { ProfileGiftButton } from "../profile-hero/profile-gift-button";
import { useFriendActions } from "../profile-hero/use-friend-actions";
import { preloadEditSounds } from "../profile-widgets/canvas/edit-sound-player";
import { ProfileMoreActions } from "./profile-more-actions";
import { ProfileVisitorActions } from "./profile-visitor-actions";
import { useStoreLink } from "./use-store-link";
import "./profile-showcase.scss";

interface ProfileHeroActionsProps {
  isEditing: boolean;
  isLocked: boolean;
  onEdit: () => void;
}

/** The buttons at the end of the photo and name row. */
export function ProfileHeroActions({
  isEditing,
  isLocked,
  onEdit,
}: Readonly<ProfileHeroActionsProps>) {
  const { isMe, userProfile } = useContext(userProfileContext);
  const { isPerformingAction, handleFriendAction } = useFriendActions();
  const { t } = useTranslation("user_profile");
  const navigate = useNavigate();
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const store = useStoreLink();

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

  if (!userProfile || isEditing) return null;

  if (!isMe) {
    return (
      <div className="profile-showcase-actions profile-showcase-actions--hero profile-showcase-actions--visitor">
        {userProfile.canReceiveCloudGift && (
          <ProfileGiftButton
            userProfile={userProfile}
            disabled={isPerformingAction}
          />
        )}
        <ProfileVisitorActions
          userProfile={userProfile}
          isLocked={isLocked}
          isPerformingAction={isPerformingAction}
          onFriendAction={(userId, action) =>
            void handleFriendAction(userId, action)
          }
        />
      </div>
    );
  }

  return (
    <div className="profile-showcase-actions profile-showcase-actions--hero profile-showcase-actions--owner">
      <Button
        ref={editButtonRef}
        data-track="profile_edit"
        data-widgets-toggle=""
        theme="outline"
        onPointerEnter={preloadEditSounds}
        onClick={onEdit}
        className="profile-showcase-actions__button"
        title={isPhone ? t("edit_profile") : undefined}
        aria-label={t("edit_profile")}
      >
        <PencilIcon />
        <span className="profile-showcase-actions__label">
          {t("edit_profile")}
        </span>
      </Button>

      <ProfileMoreActions
        isLocked={isLocked}
        isRewardAnchor={!store.isEnabled || isPhone}
        leadingItems={[
          {
            label: store.label,
            icon: <ShoppingCart size={16} />,
            show: store.isEnabled && isPhone,
            track: "shop_open",
            onClick: () => navigate("/shop"),
          },
        ]}
      />
    </div>
  );
}

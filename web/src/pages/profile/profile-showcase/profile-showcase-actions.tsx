import { useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link as RouterLink, useNavigate, useParams } from "react-router";
import cn from "classnames";
import { AppsIcon, PencilIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { CoinIcon } from "@renderer/components/gamification";
import { userProfileContext } from "@renderer/context";
import { useAppSelector, useFormat } from "@renderer/hooks";
import { buildProfilePath } from "@shared";
import { EditProfileModal } from "../edit-profile-modal/edit-profile-modal";
import { ProfileGiftButton } from "../profile-hero/profile-gift-button";
import { useFriendActions } from "../profile-hero/use-friend-actions";
import { useProfileGamification } from "../use-profile-gamification";
import { ProfileMoreActions } from "./profile-more-actions";
import { ProfileVisitorActions } from "./profile-visitor-actions";
import "./profile-showcase.scss";

interface ProfileShowcaseActionsProps {
  isEditing: boolean;
  isSaving?: boolean;
  canCustomize?: boolean;
  isLocked?: boolean;
  onToggleEditing: () => void;
}

export function ProfileShowcaseActions({
  isEditing,
  isSaving = false,
  canCustomize = true,
  isLocked = false,
  onToggleEditing,
}: Readonly<ProfileShowcaseActionsProps>) {
  const [showEditProfileModal, setShowEditProfileModal] = useState(false);
  const { isMe, userProfile } = useContext(userProfileContext);
  const { isPerformingAction, handleFriendAction } = useFriendActions();
  const { coins } = useProfileGamification();
  const { formatNumber } = useFormat();
  const { t } = useTranslation("user_profile");
  const navigate = useNavigate();
  const isShopEnabled = useAppSelector(
    (state) => state.gamification.isEnabled && state.gamification.isShopEnabled
  );

  const { userId: routeUserId, tab: routeTab } = useParams();
  const editRequested = routeTab === "edit";

  useEffect(() => {
    if (!editRequested || !isMe || !routeUserId) return;
    setShowEditProfileModal(true);
    navigate(buildProfilePath(routeUserId), { replace: true });
  }, [editRequested, isMe, navigate, routeUserId]);

  if (!userProfile) return null;

  if (!isMe) {
    return (
      <div className="profile-showcase-actions">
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
    <div className="profile-showcase-actions">
      <EditProfileModal
        visible={showEditProfileModal}
        onClose={() => setShowEditProfileModal(false)}
      />

      {isShopEnabled && (
        <RouterLink
          to="/shop"
          data-track="profile_store"
          className="button button--outline profile-showcase-actions__button"
        >
          {t("store")}
          {coins !== null && (
            <span className="profile-showcase-actions__coins">
              <CoinIcon />
              {formatNumber(coins)}
            </span>
          )}
        </RouterLink>
      )}

      <Button
        data-track="profile_edit"
        theme="outline"
        onClick={() => {
          if (isEditing) onToggleEditing();
          setShowEditProfileModal(true);
        }}
        className="profile-showcase-actions__button"
      >
        <PencilIcon />
        {t("edit_profile")}
      </Button>

      {canCustomize && (
        <Button
          data-track="profile_customize_widgets"
          data-widgets-toggle=""
          theme="outline"
          onClick={onToggleEditing}
          disabled={isSaving}
          aria-pressed={isEditing}
          className={cn("profile-showcase-actions__button", {
            "profile-showcase-actions__button--active": isEditing,
          })}
        >
          <AppsIcon />
          {isSaving ? t("widgets_saving") : t("customize_widgets")}
        </Button>
      )}

      <ProfileMoreActions isLocked={isLocked} />
    </div>
  );
}

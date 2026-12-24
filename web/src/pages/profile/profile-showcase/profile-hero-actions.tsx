import { useContext, useEffect, useRef, useState } from "react";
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
import { EditProfileModal } from "../edit-profile-modal/edit-profile-modal";
import { ProfileGiftButton } from "../profile-hero/profile-gift-button";
import { useFriendActions } from "../profile-hero/use-friend-actions";
import { ProfileMoreActions } from "./profile-more-actions";
import { ProfileVisitorActions } from "./profile-visitor-actions";
import { useStoreLink } from "./use-store-link";
import "./profile-showcase.scss";

interface ProfileHeroActionsProps {
  isEditingWidgets: boolean;
  isLocked: boolean;
  onToggleEditing: () => void;
}

/** The buttons at the end of the photo and name row. */
export function ProfileHeroActions({
  isEditingWidgets,
  isLocked,
  onToggleEditing,
}: Readonly<ProfileHeroActionsProps>) {
  const [showEditProfileModal, setShowEditProfileModal] = useState(false);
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
    setShowEditProfileModal(true);
    navigate(buildProfilePath(routeUserId), { replace: true });
  }, [editRequested, isMe, navigate, routeUserId]);

  const editButtonRef = useRef<HTMLButtonElement>(null);
  const wasEditOpenRef = useRef(false);
  useEffect(() => {
    const wasClosed = wasEditOpenRef.current && !showEditProfileModal;
    wasEditOpenRef.current = showEditProfileModal;
    if (wasClosed) focusIfLost(editButtonRef.current);
  }, [showEditProfileModal]);

  if (!userProfile) return null;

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
      <EditProfileModal
        visible={showEditProfileModal}
        onClose={() => setShowEditProfileModal(false)}
      />

      <Button
        ref={editButtonRef}
        data-track="profile_edit"
        theme="outline"
        onClick={() => {
          if (isEditingWidgets) onToggleEditing();
          setShowEditProfileModal(true);
        }}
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

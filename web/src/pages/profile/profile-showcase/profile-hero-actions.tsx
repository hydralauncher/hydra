import { useContext } from "react";
import { useNavigate } from "react-router";
import { ShoppingCart } from "lucide-react";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { userProfileContext } from "@renderer/context";
import { ProfileGiftButton } from "../profile-hero/profile-gift-button";
import { useFriendActions } from "../profile-hero/use-friend-actions";
import { ProfileOwnerButtons } from "./profile-owner-buttons";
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
  const navigate = useNavigate();
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const store = useStoreLink();

  if (!userProfile || isEditing || (isMe && !isPhone)) return null;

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
      <ProfileOwnerButtons
        isEditing={isEditing}
        isLabelHidden
        isRewardAnchor
        onEdit={onEdit}
        leadingItems={[
          {
            label: store.label,
            icon: <ShoppingCart size={16} />,
            show: store.isEnabled,
            track: "shop_open",
            onClick: () => navigate("/shop"),
          },
        ]}
      />
    </div>
  );
}

import { useContext, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link as RouterLink, useNavigate, useParams } from "react-router";
import cn from "classnames";
import { AppsIcon, PencilIcon } from "@primer/octicons-react";
import { ShoppingCart } from "lucide-react";
import { Button } from "@renderer/components";
import { CoinIcon } from "@renderer/components/gamification";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { userProfileContext } from "@renderer/context";
import { useAppSelector, useFormat } from "@renderer/hooks";
import { buildProfilePath } from "@shared";
import { focusIfLost } from "../focus-if-lost";
import { EditProfileModal } from "../edit-profile-modal/edit-profile-modal";
import { ProfileGiftButton } from "../profile-hero/profile-gift-button";
import { useFriendActions } from "../profile-hero/use-friend-actions";
import { useProfileGamification } from "../use-profile-gamification";
import { ProfileMoreActions } from "./profile-more-actions";
import { ProfileVisitorActions } from "./profile-visitor-actions";
import { useFittingStep } from "./use-fitting-step";
import "./profile-showcase.scss";

const LAST_OWNER_STEP = 3;
const LAST_VISITOR_STEP = 2;

const getLastStep = (isPhone: boolean, isMe: boolean) => {
  if (isPhone) return 0;
  return isMe ? LAST_OWNER_STEP : LAST_VISITOR_STEP;
};

interface ProfileShowcaseActionsProps {
  isEditing: boolean;
  isSaving?: boolean;
  canCustomize?: boolean;
  isOverview?: boolean;
  isLocked?: boolean;
  onToggleEditing: () => void;
}

export function ProfileShowcaseActions({
  isEditing,
  isSaving = false,
  canCustomize = true,
  isOverview = true,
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

  const editButtonRef = useRef<HTMLButtonElement>(null);
  const wasEditOpenRef = useRef(false);
  useEffect(() => {
    const wasClosed = wasEditOpenRef.current && !showEditProfileModal;
    wasEditOpenRef.current = showEditProfileModal;
    if (wasClosed) focusIfLost(editButtonRef.current);
  }, [showEditProfileModal]);

  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const { actionsRef, step } = useFittingStep(getLastStep(isPhone, isMe));

  if (!userProfile) return null;

  if (!isMe) {
    return (
      <div ref={actionsRef} className="profile-showcase-actions">
        {userProfile.canReceiveCloudGift && (
          <ProfileGiftButton
            userProfile={userProfile}
            disabled={isPerformingAction}
            title={step >= 2 ? t("gift_cloud") : undefined}
            labelClassName="profile-showcase-actions__label profile-showcase-actions__label--until-2"
          />
        )}
        <ProfileVisitorActions
          userProfile={userProfile}
          isLocked={isLocked}
          isPerformingAction={isPerformingAction}
          isMessageLabelHidden={step >= 1}
          onFriendAction={(userId, action) =>
            void handleFriendAction(userId, action)
          }
        />
      </div>
    );
  }

  const isStoreButtonVisible = isShopEnabled && !isPhone;
  const storeLabel =
    coins === null
      ? t("store")
      : t("store_with_balance", { coins: formatNumber(coins) });
  const customizeLabel = isSaving
    ? t("widgets_saving")
    : t("customize_widgets");

  const editButton = (
    <Button
      key="edit"
      ref={editButtonRef}
      data-track="profile_edit"
      theme="outline"
      onClick={() => {
        if (isEditing) onToggleEditing();
        setShowEditProfileModal(true);
      }}
      className="profile-showcase-actions__button"
      title={step >= 2 ? t("edit_profile") : undefined}
      aria-label={t("edit_profile")}
    >
      <PencilIcon />
      <span className="profile-showcase-actions__label profile-showcase-actions__label--until-2">
        {t("edit_profile")}
      </span>
    </Button>
  );

  const customizeButton = canCustomize && (isOverview || isPhone) && (
    <Button
      key="customize"
      data-track="profile_customize_widgets"
      data-widgets-toggle=""
      theme="outline"
      onClick={onToggleEditing}
      disabled={isSaving}
      aria-pressed={isEditing}
      title={step >= 1 || isPhone ? customizeLabel : undefined}
      aria-label={customizeLabel}
      className={cn("profile-showcase-actions__button", {
        "profile-showcase-actions__button--active": isEditing,
      })}
    >
      <AppsIcon />
      <span className="profile-showcase-actions__label profile-showcase-actions__label--until-2">
        {isSaving ? (
          customizeLabel
        ) : (
          <>
            <span className="profile-showcase-actions__long-label">
              {customizeLabel}
            </span>
            <span className="profile-showcase-actions__short-label">
              {t("customize_short")}
            </span>
          </>
        )}
      </span>
    </Button>
  );

  return (
    <div ref={actionsRef} className="profile-showcase-actions">
      <EditProfileModal
        visible={showEditProfileModal}
        onClose={() => setShowEditProfileModal(false)}
      />

      {isStoreButtonVisible && (
        <RouterLink
          to="/shop"
          data-track="shop_open"
          data-gamification-coins=""
          className="button button--outline profile-showcase-actions__button profile-showcase-actions__store"
          title={step >= 3 ? storeLabel : undefined}
          aria-label={storeLabel}
        >
          <ShoppingCart size={16} />
          <span className="profile-showcase-actions__label profile-showcase-actions__label--until-3">
            {t("store")}
          </span>
          {coins !== null && (
            <span className="profile-showcase-actions__coins">
              <CoinIcon />
              {formatNumber(coins)}
            </span>
          )}
        </RouterLink>
      )}

      {isPhone ? [customizeButton, editButton] : [editButton, customizeButton]}

      <ProfileMoreActions
        isLocked={isLocked}
        isRewardAnchor={!isStoreButtonVisible}
        leadingItems={[
          {
            label: storeLabel,
            icon: <ShoppingCart size={16} />,
            show: isShopEnabled && isPhone,
            track: "shop_open",
            onClick: () => navigate("/shop"),
          },
        ]}
      />
    </div>
  );
}

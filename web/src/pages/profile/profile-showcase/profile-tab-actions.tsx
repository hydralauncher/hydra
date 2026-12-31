import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { Link as RouterLink } from "react-router";
import { ShoppingCart } from "lucide-react";
import { CoinIcon } from "@renderer/components/gamification";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { userProfileContext } from "@renderer/context";
import { ProfileOwnerButtons } from "./profile-owner-buttons";
import { useFittingStep } from "./use-fitting-step";
import { useStoreLink } from "./use-store-link";
import "./profile-showcase.scss";

const LAST_STEP = 3;

interface ProfileTabActionsProps {
  isEditing: boolean;
  onEdit: () => void;
}

export function ProfileTabActions(props: Readonly<ProfileTabActionsProps>) {
  const { isMe } = useContext(userProfileContext);
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);

  return isMe && !isPhone ? <OwnerTabActions {...props} /> : null;
}

function OwnerTabActions({
  isEditing,
  onEdit,
}: Readonly<ProfileTabActionsProps>) {
  const { t } = useTranslation("user_profile");
  const { actionsRef, step } = useFittingStep(LAST_STEP);
  const store = useStoreLink();

  return (
    <div
      ref={actionsRef}
      inert={isEditing}
      className="profile-showcase-actions profile-showcase-actions--tabs"
    >
      {store.isEnabled && (
        <RouterLink
          to="/shop"
          data-track="shop_open"
          data-gamification-coins=""
          className="button button--outline profile-showcase-actions__button profile-showcase-actions__store"
          title={step >= 1 ? store.label : undefined}
          aria-label={store.label}
        >
          <ShoppingCart size={16} />
          <span className="profile-showcase-actions__label profile-showcase-actions__label--until-1">
            {t("store")}
          </span>
          {store.balance !== null && (
            <span className="profile-showcase-actions__coins">
              <CoinIcon />
              {store.balance}
            </span>
          )}
        </RouterLink>
      )}

      <ProfileOwnerButtons
        isEditing={isEditing}
        isLabelHidden={step >= 2}
        isRewardAnchor={!store.isEnabled}
        onEdit={onEdit}
      />
    </div>
  );
}

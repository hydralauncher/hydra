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
import { useFittingStep } from "./use-fitting-step";
import { useStoreLink } from "./use-store-link";
import "./profile-showcase.scss";

const LAST_STEP = 1;

export function ProfileTabActions() {
  const { isMe } = useContext(userProfileContext);
  const { t } = useTranslation("user_profile");
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const { actionsRef, step } = useFittingStep(LAST_STEP);
  const store = useStoreLink();

  if (!isMe || !store.isEnabled || isPhone) return null;

  return (
    <div
      ref={actionsRef}
      className="profile-showcase-actions profile-showcase-actions--tabs"
    >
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
    </div>
  );
}

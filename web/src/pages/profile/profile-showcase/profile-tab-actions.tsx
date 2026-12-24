import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { Link as RouterLink } from "react-router";
import cn from "classnames";
import { AppsIcon } from "@primer/octicons-react";
import { ShoppingCart } from "lucide-react";
import { Button } from "@renderer/components";
import { CoinIcon } from "@renderer/components/gamification";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { userProfileContext } from "@renderer/context";
import { useFittingStep } from "./use-fitting-step";
import { useStoreLink } from "./use-store-link";
import "./profile-showcase.scss";

const LAST_STEP = 4;

interface ProfileTabActionsProps {
  isEditing: boolean;
  isSaving: boolean;
  canCustomize: boolean;
  isOverview: boolean;
  onToggleEditing: () => void;
}

/** The owner's buttons at the end of the tab row. */
export function ProfileTabActions({
  isEditing,
  isSaving,
  canCustomize,
  isOverview,
  onToggleEditing,
}: Readonly<ProfileTabActionsProps>) {
  const { isMe } = useContext(userProfileContext);
  const { t } = useTranslation("user_profile");
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const { actionsRef, step } = useFittingStep(isPhone ? 0 : LAST_STEP);
  const store = useStoreLink();

  if (!isMe) return null;

  const customizeLabel = isSaving
    ? t("widgets_saving")
    : t("customize_widgets");

  return (
    <div
      ref={actionsRef}
      className="profile-showcase-actions profile-showcase-actions--tabs"
    >
      {store.isEnabled && !isPhone && (
        <RouterLink
          to="/shop"
          data-track="shop_open"
          data-gamification-coins=""
          className="button button--outline profile-showcase-actions__button profile-showcase-actions__store"
          title={step >= 3 ? store.label : undefined}
          aria-label={store.label}
        >
          <ShoppingCart size={16} />
          <span className="profile-showcase-actions__label profile-showcase-actions__label--until-3">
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

      {canCustomize && (isOverview || isPhone) && (
        <Button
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
      )}
    </div>
  );
}

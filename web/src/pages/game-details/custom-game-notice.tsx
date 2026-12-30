import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { LockIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { gameDetailsContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import "./custom-game-notice.scss";

export function CustomGameNotice() {
  const { t } = useTranslation(["game_details", "settings"]);
  const { game } = useContext(gameDetailsContext);
  const { hasActiveSubscription } = useUserDetails();
  const isOnProfile = !game?.isHiddenFromOthers && !game?.isConcealed;

  return (
    <div className="custom-game-notice" role="status">
      <LockIcon size={20} className="custom-game-notice__icon" />
      <div className="custom-game-notice__text">
        <strong className="custom-game-notice__title">
          {t("custom_game_private_title")}
        </strong>
        {(isOnProfile || !hasActiveSubscription) && (
          <span className="custom-game-notice__description">
            {t(
              hasActiveSubscription
                ? "custom_game_private_description"
                : "custom_game_expired_description"
            )}
          </span>
        )}
      </div>
      {!hasActiveSubscription && (
        <Button
          theme="cloud"
          data-track="cloud_checkout"
          onClick={() => bridge.openCheckout()}
        >
          {t("renew_subscription", { ns: "settings" })}
        </Button>
      )}
    </div>
  );
}

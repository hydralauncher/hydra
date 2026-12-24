import { useTranslation } from "react-i18next";
import { useAppSelector, useFormat } from "@renderer/hooks";
import { useProfileGamification } from "../use-profile-gamification";

export function useStoreLink() {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { coins } = useProfileGamification();
  const isEnabled = useAppSelector(
    (state) => state.gamification.isEnabled && state.gamification.isShopEnabled
  );
  const balance = coins === null ? null : formatNumber(coins);

  return {
    isEnabled,
    balance,
    label:
      balance === null
        ? t("store")
        : t("store_with_balance", { coins: balance }),
  };
}

import { useTranslation } from "react-i18next";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { useFormat } from "@renderer/hooks";

export function useSearchPlaceholder(gameCount: number) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);

  return isPhone && gameCount > 0
    ? t("library_search_count", {
        count: gameCount,
        replace: { count: formatNumber(gameCount) },
      })
    : t("widget_case_search");
}

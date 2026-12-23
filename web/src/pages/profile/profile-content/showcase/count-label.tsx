import { useTranslation } from "react-i18next";
import { useFormat } from "@renderer/hooks";
import "./showcase.scss";
import "./count-label.scss";

interface CountLabelProps {
  kind: "games" | "shots" | "reviews";
  shown: number;
  total?: number;
  isLoading?: boolean;
}

export function CountLabel({
  kind,
  shown,
  total = shown,
  isLoading = false,
}: Readonly<CountLabelProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();

  if (isLoading) {
    return (
      <span className="showcase-count" role="status" aria-label={t("loading")}>
        <span className="showcase-count__loading" />
      </span>
    );
  }

  return (
    <span className="showcase-count" role="status">
      {shown === total
        ? t(`tab_${kind}_count`, {
            count: total,
            replace: { count: formatNumber(total) },
          })
        : t(`tab_${kind}_count_filtered`, {
            shown: formatNumber(shown),
            total: formatNumber(total),
          })}
    </span>
  );
}

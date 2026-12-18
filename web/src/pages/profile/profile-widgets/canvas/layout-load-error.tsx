import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components";

interface LayoutLoadErrorProps {
  onRetry: () => void;
}

export function LayoutLoadError({ onRetry }: Readonly<LayoutLoadErrorProps>) {
  const { t } = useTranslation("user_profile");
  return (
    <div className="widget-canvas__error" role="alert">
      <p>{t("profile_layout_load_failed")}</p>
      <Button theme="outline" onClick={onRetry}>
        {t("profile_layout_retry")}
      </Button>
    </div>
  );
}

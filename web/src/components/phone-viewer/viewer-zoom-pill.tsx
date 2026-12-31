import { useTranslation } from "react-i18next";

export function ViewerZoomPill({ scale }: Readonly<{ scale: number }>) {
  const { t, i18n } = useTranslation("screenshots");
  const amount = new Intl.NumberFormat(i18n.language, {
    minimumFractionDigits: 1,
  }).format(scale);

  return (
    <div className="phone-viewer__zoom">
      {amount}× <small>{t("viewer_zoom_reset")}</small>
    </div>
  );
}

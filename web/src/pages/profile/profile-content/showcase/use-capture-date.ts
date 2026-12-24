import { useMemo } from "react";
import { useTranslation } from "react-i18next";

export function useCaptureDate() {
  const { i18n } = useTranslation();

  return useMemo(() => {
    const formatter = new Intl.DateTimeFormat(i18n.language, {
      day: "numeric",
      month: "short",
      year: "numeric",
    });
    return (time: number) => formatter.format(time);
  }, [i18n.language]);
}

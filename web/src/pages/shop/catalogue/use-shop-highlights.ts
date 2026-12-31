import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { ShopHighlight, ShopHighlightsResponse } from "@types";

export function useShopHighlights() {
  const { i18n } = useTranslation();
  const [highlights, setHighlights] = useState<readonly ShopHighlight[] | null>(
    null
  );
  const language = i18n.language;

  useEffect(() => {
    let isCancelled = false;
    bridge.hydraApi
      .get<ShopHighlightsResponse>(
        `/shop/highlights?locale=${encodeURIComponent(language)}`
      )
      .then((response) => {
        if (!isCancelled) setHighlights(response.highlights);
      })
      .catch((error) => {
        if (isCancelled) return;
        logger.error("Failed to load the shop highlights", error);
        setHighlights((current) => current ?? []);
      });
    return () => {
      isCancelled = true;
    };
  }, [language]);

  return highlights;
}

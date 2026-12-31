import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import {
  loadOverview,
  type OverviewResponse,
} from "@renderer/pages/profile/profile-widgets/layout/overview-api";
import { rememberGameStats } from "@renderer/pages/profile/profile-widgets/layout/game-stats";
import { setLayoutRules } from "@renderer/pages/profile/profile-widgets/layout/layout-rules";
import type { ShopWidgetsResponse } from "@types";
import type { LoadStatus } from "./use-shop-frames";

export function useShopWidgets(userId: string, isEnabled: boolean) {
  const { i18n } = useTranslation();
  const [overview, setOverview] = useState<OverviewResponse | null>(null);
  const [widgetTypes, setWidgetTypes] = useState<readonly string[]>([]);
  const [status, setStatus] = useState<LoadStatus>("loading");
  const requestRef = useRef(0);
  const language = i18n.language;

  const load = useCallback(async () => {
    const request = ++requestRef.current;
    try {
      const [overviewResult, catalogueResult] = await Promise.allSettled([
        loadOverview(userId),
        bridge.hydraApi.get<ShopWidgetsResponse>("/shop/widgets"),
      ]);
      if (request !== requestRef.current) return;
      if (overviewResult.status === "rejected") throw overviewResult.reason;
      const loaded = overviewResult.value;
      setLayoutRules(loaded.rules);
      rememberGameStats(userId, loaded);
      setOverview(loaded);
      if (catalogueResult.status === "rejected") throw catalogueResult.reason;
      setWidgetTypes(catalogueResult.value.widgets.map(({ type }) => type));
      setStatus("ready");
    } catch (error) {
      if (request !== requestRef.current) return;
      logger.error("Failed to load the shop widgets", error);
      setStatus((current) => (current === "ready" ? current : "failed"));
    }
  }, [userId]);

  useEffect(() => {
    if (!isEnabled) return undefined;
    void load();
    return () => {
      requestRef.current += 1;
    };
  }, [isEnabled, language, load]);

  const retry = useCallback(() => {
    setStatus("loading");
    void load();
  }, [load]);

  return {
    overview,
    widgetTypes,
    status: isEnabled ? status : ("ready" as const),
    refresh: load,
    retry,
  };
}

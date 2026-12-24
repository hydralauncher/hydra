import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { Badge } from "@types";
import { ENGLISH, isEnglish } from "../search-text";

const NO_BADGES: ReadonlyMap<string, Badge> = new Map();

let request: Promise<ReadonlyMap<string, Badge>> | null = null;

const loadEnglishBadges = () => {
  request ??= bridge.hydraApi
    .get<Badge[]>(`/badges?locale=${ENGLISH}`, { needsAuth: false })
    .then((badges) => new Map(badges.map((badge) => [badge.name, badge])))
    .catch((error: unknown) => {
      logger.error(error);
      request = null;
      return NO_BADGES;
    });
  return request;
};

export function useEnglishBadges(isSearching: boolean) {
  const { i18n } = useTranslation();
  const [badges, setBadges] = useState(NO_BADGES);
  const isNeeded = isSearching && !isEnglish(i18n.language);

  useEffect(() => {
    if (!isNeeded) return undefined;
    let cancelled = false;
    void loadEnglishBadges().then((loaded) => {
      if (!cancelled) setBadges(loaded);
    });
    return () => {
      cancelled = true;
    };
  }, [isNeeded]);

  return badges;
}

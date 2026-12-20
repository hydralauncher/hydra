import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { WidgetSettings } from "../layout/layout-document";
import { achKey, type AchRef } from "./ach-settings-model";
import { gameHero } from "./game-art";
import { loadGameAchievements } from "./game-achievements";
import { useWidgetSeed } from "./overview-seed";
import { useProfileGames } from "./use-profile-games";

export interface ShowcaseAchievement {
  key: string;
  displayName: string;
  description: string;
  iconUrl: string | null;
  percentage: number | null;
  gameTitle: string | null;
  gameIconUrl: string | null;
  backgroundUrl: string | null;
}

interface LayoutAchievement extends AchRef {
  displayName: string;
  description: string;
  iconUrl: string | null;
  globalUnlockPercentage: number | null;
  gameTitle: string | null;
  gameIconUrl: string | null;
  gameHeroImageUrl: string | null;
  souvenirImageUrl: string | null;
}

const fromLayoutItems = (items: LayoutAchievement[]): ShowcaseAchievement[] =>
  items.map((item) => ({
    key: achKey(item),
    displayName: item.displayName,
    description: item.description,
    iconUrl: item.iconUrl,
    percentage: item.globalUnlockPercentage,
    gameTitle: item.gameTitle,
    gameIconUrl: item.gameIconUrl,
    backgroundUrl: item.souvenirImageUrl ?? item.gameHeroImageUrl,
  }));

export function useShowcaseAchievements(
  refs: AchRef[],
  widgetId?: string,
  settings?: WidgetSettings
) {
  const { i18n } = useTranslation();
  const { userProfile, isMe } = useContext(userProfileContext);
  const { userDetails, hasActiveSubscription } = useUserDetails();
  const seed = useWidgetSeed(widgetId, settings, "ach");
  const games = useProfileGames(seed === null);
  const userId = userProfile?.id;
  const language = i18n.language;
  const refsKey = refs.map(achKey).join("|");
  const [items, setItems] = useState<ShowcaseAchievement[] | null>(null);
  const seeded = useMemo(
    () =>
      seed && Array.isArray(seed.items)
        ? fromLayoutItems(seed.items as LayoutAchievement[])
        : null,
    [seed]
  );

  const gameByKey = useMemo(
    () => new Map(games.map((game) => [`${game.shop}:${game.objectId}`, game])),
    [games]
  );

  useEffect(() => {
    if (!userId || seeded) return undefined;
    let cancelled = false;

    const fromOwner = async () => {
      if (!hasActiveSubscription) return [];
      const resolved = await Promise.all(
        refs.map(async (ref) => {
          const list = await loadGameAchievements(userId, ref, language);
          const found = list.find(
            (achievement) =>
              achievement.unlocked !== false && achievement.name === ref.name
          );
          if (!found) return null;
          const game = gameByKey.get(`${ref.shop}:${ref.objectId}`);
          return {
            key: achKey(ref),
            displayName: found.displayName,
            description: found.description ?? "",
            iconUrl: found.icon || null,
            percentage: found.globalUnlockPercentage ?? null,
            gameTitle: game?.title ?? null,
            gameIconUrl: game?.iconUrl ?? null,
            backgroundUrl: game ? gameHero(game) : null,
          };
        })
      );
      return resolved.filter(
        (item): item is ShowcaseAchievement => item !== null
      );
    };

    const fromLayout = async () => {
      const response = await bridge.hydraApi.get<{
        items: LayoutAchievement[];
      }>(`/users/${userId}/layout/achievements?language=${language}`, {
        needsAuth: Boolean(userDetails?.id),
      });
      return fromLayoutItems(response?.items ?? []);
    };

    (isMe ? fromOwner() : fromLayout())
      .then((next) => {
        if (!cancelled) setItems(next);
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setItems([]);
      });
    return () => {
      cancelled = true;
    };
  }, [
    userId,
    isMe,
    language,
    refsKey,
    gameByKey,
    userDetails?.id,
    seeded,
    hasActiveSubscription,
  ]);

  return seeded ?? items;
}

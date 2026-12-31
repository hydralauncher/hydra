import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useAppSelector } from "@renderer/hooks";
import type { WidgetType } from "@renderer/pages/profile/profile-widgets/layout/layout-document";
import type { OverviewResponse } from "@renderer/pages/profile/profile-widgets/layout/overview-api";
import {
  hasWidgetRule,
  isCloudOnly,
} from "@renderer/pages/profile/profile-widgets/layout/layout-rules";
import {
  WIDGET_REGISTRY,
  widgetSpec,
} from "@renderer/pages/profile/profile-widgets/registry/widget-registry";
import { useGameStatsStatus } from "@renderer/pages/profile/profile-widgets/registry/use-game-stats-status";
import { ENGLISH } from "@renderer/pages/profile/profile-widgets/search-text";
import type { ShopFrameCollection } from "@types";
import { steamIdOf, type ShopGame } from "./shop-games";
import type { ShopFrameItem, ShopItem, ShopWidgetItem } from "./shop-model";

const NAME_SEPARATOR = " · ";
const NEW_FOR_MS = 14 * 24 * 60 * 60 * 1000;

const isGameCollection = (collection: ShopFrameCollection) =>
  collection.iconName === null || steamIdOf(collection.slug) !== null;

const toFrameItems = (
  collections: readonly ShopFrameCollection[]
): ShopFrameItem[] => {
  const newSince = Date.now() - NEW_FOR_MS;
  return collections.flatMap((collection) =>
    collection.frames.map((frame) => {
      const releasedAt = Date.parse(frame.releasedAt) || 0;
      return {
        id: `frame:${frame.key}`,
        kind: "frame",
        name: frame.name,
        description: null,
        game: isGameCollection(collection) ? collection.slug : null,
        price: frame.price,
        isOwned: frame.isOwned,
        isNew: releasedAt > newSince,
        releasedAt,
        searchTexts: [
          `${frame.name} ${collection.title} ${collection.author.name}`,
        ],
        frame,
        collection,
      };
    })
  );
};

export function useShopItems(
  collections: readonly ShopFrameCollection[],
  overview: OverviewResponse | null,
  widgetTypes: readonly string[]
) {
  const { t, i18n } = useTranslation("user_profile");
  const library = useAppSelector((state) => state.library.value);
  const { hasStats, statsKnown } = useGameStatsStatus();
  const areSavesKnown =
    Boolean(overview?.gameStats) && Object.values(statsKnown).every(Boolean);

  const items = useMemo<ShopItem[]>(() => {
    const inEnglish = i18n.getFixedT(ENGLISH, "user_profile");
    const placed = new Set(overview?.layout.widgets.map(({ type }) => type));
    const known = new Map<string, WidgetType>(
      overview
        ? WIDGET_REGISTRY.filter(({ id }) => hasWidgetRule(id)).map(
            ({ id }) => [id, id]
          )
        : []
    );
    const widgets: ShopWidgetItem[] = widgetTypes
      .flatMap((type) => known.get(type) ?? [])
      .map((id) => {
        const spec = widgetSpec(id);
        const fullName = t(`widget_${id}_name`);
        const description = t(`widget_${id}_desc`);
        const separator = spec.statsGame
          ? fullName.indexOf(NAME_SEPARATOR)
          : -1;
        const [w, h] = spec.sizes[0];
        return {
          id: `widget:${id}`,
          kind: spec.statsGame ? "game-widget" : "hydra-widget",
          name:
            separator < 0
              ? fullName
              : fullName.slice(separator + NAME_SEPARATOR.length),
          description,
          game: spec.statsGame ?? null,
          price: null,
          isOwned: false,
          isNew: false,
          releasedAt: 0,
          searchTexts: [
            `${fullName} ${description}`,
            [`widget_${id}_name`, `widget_${id}_desc`]
              .map((key) => inEnglish(key))
              .join(" "),
          ],
          widget: id,
          gameName: separator < 0 ? null : fullName.slice(0, separator),
          isCloudOnly: isCloudOnly(id),
          isOnProfile: placed.has(id),
          isSingleton: spec.singleton,
          size: { w, h },
        };
      });
    return [...widgets, ...toFrameItems(collections)];
  }, [collections, i18n, overview, t, widgetTypes]);

  const games = useMemo(() => {
    const libraryIcons = new Map(
      library
        .filter(({ shop }) => shop === "steam")
        .map((game) => [game.objectId, game.customIconUrl ?? game.iconUrl])
    );
    const bySlug = new Map<string, ShopGame>();
    for (const item of items) {
      if (!item.game) continue;
      const steamId = steamIdOf(item.game);
      const known = bySlug.get(item.game);
      const statsGame =
        WIDGET_REGISTRY.find(({ statsGame }) => statsGame === item.game)
          ?.statsGame ?? null;
      const hasSave = statsGame !== null && hasStats[statsGame];
      const game: ShopGame = known ?? {
        slug: item.game,
        name:
          item.kind === "frame" ? item.collection.title : (item.gameName ?? ""),
        iconUrl: (steamId && libraryIcons.get(steamId)) || null,
        statsGame,
        isMine: hasSave || (steamId !== null && libraryIcons.has(steamId)),
        hasSave,
        widgetCount: 0,
        frameCount: 0,
        frameAuthor: null,
      };
      if (item.kind === "frame") {
        game.frameCount += 1;
        game.frameAuthor = item.collection.author.name;
        game.iconUrl = item.collection.iconUrl ?? game.iconUrl;
      } else {
        game.widgetCount += 1;
      }
      bySlug.set(item.game, game);
    }
    return new Map(
      [...bySlug].sort(
        ([, a], [, b]) =>
          Number(b.isMine) - Number(a.isMine) || a.name.localeCompare(b.name)
      )
    );
  }, [hasStats, items, library]);

  return { items, games, areSavesKnown };
}

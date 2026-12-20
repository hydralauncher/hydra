import type { WidgetSettings } from "../layout/layout-document";
import type { ArtMode } from "./game-art";

export type FavStyle = "art" | "blur" | "card";

export interface FavSettings {
  game: { shop: string; objectId: string } | null;
  style: FavStyle;
  title: "name" | "logo";
  stats: boolean;
  art: ArtMode;
}

export const MAX_GAME_ID_LENGTH = 255;

export const DEFAULT_FAV_SETTINGS: WidgetSettings = {
  style: "art",
  title: "name",
  stats: true,
  art: "default",
};

export function readFavSettings(settings: WidgetSettings): FavSettings {
  const { shop, objectId } = settings;
  const hasGame = (value: unknown): value is string =>
    typeof value === "string" &&
    value.length > 0 &&
    value.length <= MAX_GAME_ID_LENGTH;
  return {
    game: hasGame(shop) && hasGame(objectId) ? { shop, objectId } : null,
    style:
      settings.style === "card" || settings.style === "blur"
        ? settings.style
        : "art",
    title: settings.title === "logo" ? "logo" : "name",
    stats: settings.stats !== false,
    art: settings.art === "hero" ? "hero" : "default",
  };
}

export function normalizeFavSettings(settings: WidgetSettings): WidgetSettings {
  const { game, style, title, stats, art } = readFavSettings(settings);
  return {
    ...(game ? { shop: game.shop, objectId: game.objectId } : {}),
    style,
    title,
    stats,
    art,
  };
}

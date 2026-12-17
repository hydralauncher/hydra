import type { WidgetSettings } from "../layout/layout-document";
import type { ArtMode } from "./game-art";

export interface FavSettings {
  game: { shop: string; objectId: string } | null;
  style: "art" | "card";
  title: "name" | "logo";
  stats: boolean;
  art: ArtMode;
}

export const DEFAULT_FAV_SETTINGS: FavSettings = {
  game: null,
  style: "art",
  title: "name",
  stats: true,
  art: "default",
};

export function readFavSettings(settings: WidgetSettings): FavSettings {
  const game = settings.game as Record<string, unknown> | null | undefined;
  return {
    game:
      game && typeof game.shop === "string" && typeof game.objectId === "string"
        ? { shop: game.shop, objectId: game.objectId }
        : null,
    style: settings.style === "card" ? "card" : "art",
    title: settings.title === "logo" ? "logo" : "name",
    stats: settings.stats !== false,
    art: settings.art === "hero" ? "hero" : "default",
  };
}

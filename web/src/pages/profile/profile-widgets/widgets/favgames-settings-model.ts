import type { WidgetSettings } from "../layout/layout-document";

export const MAX_GAME_ID_LENGTH = 255;

export interface GameRef {
  shop: string;
  objectId: string;
}

export interface FavgamesSettings {
  game: GameRef | null;
  style: "art" | "card";
  title: "name" | "logo";
  stats: boolean;
}

const isGameId = (value: unknown): value is string =>
  typeof value === "string" &&
  value.length > 0 &&
  value.length <= MAX_GAME_ID_LENGTH;

export function readGameRef(value: unknown): GameRef | null {
  if (!value || typeof value !== "object") return null;
  const { shop, objectId } = value as Record<string, unknown>;
  return isGameId(shop) && isGameId(objectId) ? { shop, objectId } : null;
}

export function readFavgamesSettings(
  settings: WidgetSettings
): FavgamesSettings {
  return {
    game: readGameRef(settings.game),
    style: settings.style === "card" ? "card" : "art",
    title: settings.title === "logo" ? "logo" : "name",
    stats: settings.stats !== false,
  };
}

export function normalizeFavgamesSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { game, style, title, stats } = readFavgamesSettings(settings);
  return { ...(game ? { game } : {}), style, title, stats };
}

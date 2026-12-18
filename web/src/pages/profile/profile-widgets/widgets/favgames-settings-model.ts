import type { WidgetSettings } from "../layout/layout-document";

export const MAX_GAME_ID_LENGTH = 255;

export interface GameRef {
  shop: string;
  objectId: string;
}

const ART_URL_MAX_LENGTH = 512;
const ART_HOST_PATTERN = /^cdn\d*\.steamgriddb\.com$/;

export interface FavgamesSettings {
  game: GameRef | null;
  style: "art" | "card";
  title: "name" | "logo";
  stats: boolean;
  hero: string | null;
  cover: string | null;
}

export function readArtUrl(value: unknown): string | null {
  if (typeof value !== "string" || value.length > ART_URL_MAX_LENGTH) {
    return null;
  }
  try {
    const url = new URL(value);
    const isPlain = !url.username && !url.password && !url.port;
    return url.protocol === "https:" &&
      isPlain &&
      ART_HOST_PATTERN.test(url.hostname)
      ? value
      : null;
  } catch {
    return null;
  }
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
    hero: readArtUrl(settings.hero),
    cover: readArtUrl(settings.cover),
  };
}

export function normalizeFavgamesSettings(
  settings: WidgetSettings
): WidgetSettings {
  const { game, style, title, stats, hero, cover } =
    readFavgamesSettings(settings);
  return {
    ...(game ? { game } : {}),
    style,
    title,
    stats,
    ...(hero ? { hero } : {}),
    ...(cover ? { cover } : {}),
  };
}

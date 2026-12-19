import type { WidgetSettings } from "../layout/layout-document";
import { maxOf, readBool, readEnum, settingRule } from "../layout/layout-rules";

export interface GameRef {
  shop: string;
  objectId: string;
}

export interface FavgamesSettings {
  game: GameRef | null;
  style: "art" | "card";
  title: "name" | "logo";
  stats: boolean;
  hero: string | null;
  cover: string | null;
}

export function readArtUrl(value: unknown, key = "hero"): string | null {
  const rule = settingRule("favgames", key);
  if (!rule?.hostPattern) return null;
  if (
    typeof value !== "string" ||
    value.length > maxOf("favgames", key, "maxLength")
  ) {
    return null;
  }
  try {
    const url = new URL(value);
    const isPlain = !url.username && !url.password && !url.port;
    return url.protocol === "https:" &&
      isPlain &&
      new RegExp(rule.hostPattern).test(url.hostname)
      ? value
      : null;
  } catch {
    return null;
  }
}

const isGameId = (value: unknown, maxLength: number): value is string =>
  typeof value === "string" && value.length > 0 && value.length <= maxLength;

export function readGameRef(
  value: unknown,
  maxLength = Number.POSITIVE_INFINITY
): GameRef | null {
  if (!value || typeof value !== "object") return null;
  const { shop, objectId } = value as Record<string, unknown>;
  return isGameId(shop, maxLength) && isGameId(objectId, maxLength)
    ? { shop, objectId }
    : null;
}

export function readFavgamesSettings(
  settings: WidgetSettings
): FavgamesSettings {
  return {
    game: readGameRef(
      settings.game,
      maxOf("favgames", "game", "maxLength")
    ),
    style: readEnum<FavgamesSettings["style"]>(
      "favgames",
      "style",
      settings.style
    ),
    title: readEnum<FavgamesSettings["title"]>(
      "favgames",
      "title",
      settings.title
    ),
    stats: readBool("favgames", "stats", settings.stats),
    hero: readArtUrl(settings.hero, "hero"),
    cover: readArtUrl(settings.cover, "cover"),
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

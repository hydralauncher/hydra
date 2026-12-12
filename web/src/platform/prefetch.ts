import i18next from "i18next";
import type { GameShop } from "@types";

import { getGameAssets, getGameShopDetails } from "@main/events/catalogue";

// The desktop app prefetches a game page's art when the pointer rests on its card:
// at most 2 at once, each kept for 20 seconds.
const MAX_IN_FLIGHT = 2;
const KEEP_MS = 20_000;
// The browser shares the API's per-IP budget with every other request, so
// prefetching is capped and stops for a while once the API pushes back.
const MAX_PER_WINDOW = 8;
const WINDOW_MS = 30_000;
const BACKOFF_MS = 60_000;

let started: number[] = [];
let pausedUntil = 0;

const isRateLimited = (error: unknown) =>
  error instanceof Error && /rate-limited/.test(error.message);

const recent = new Map<string, number>();
const inFlight = new Set<string>();
const images: HTMLImageElement[] = [];

const decode = (url: string | null | undefined) => {
  if (!url) return;
  const image = new Image();
  image.decoding = "async";
  image.src = url;
  void image.decode().catch(() => undefined);
  images.push(image);
  // Holds the art for the last two games only.
  while (images.length > 4) images.shift();
};

export const prefetchGamePage = async (shop: GameShop, objectId: string) => {
  if (shop === "custom") return;
  const key = `${shop}:${objectId}`;
  const now = Date.now();
  if ((recent.get(key) ?? 0) + KEEP_MS > now) return;
  if (inFlight.has(key) || inFlight.size >= MAX_IN_FLIGHT) return;
  if (now < pausedUntil) return;
  started = started.filter((time) => time + WINDOW_MS > now);
  if (started.length >= MAX_PER_WINDOW) return;

  started.push(now);
  recent.set(key, now);
  inFlight.add(key);
  const backOff = (error: unknown) => {
    if (isRateLimited(error)) pausedUntil = Date.now() + BACKOFF_MS;
    return null;
  };
  try {
    // Shop details (POST /games/shop-details) share a 30-a-minute budget with
    // every other write-tier call, so only classics, which the page cannot
    // show without them, prefetch details. Everything else warms the art.
    const [, assets] = await Promise.all([
      shop === "launchbox"
        ? getGameShopDetails(objectId, shop, i18next.language).catch(backOff)
        : null,
      getGameAssets(objectId, shop).catch(backOff),
    ]);
    decode(assets?.libraryHeroImageUrl);
    decode(assets?.logoImageUrl);
  } finally {
    inFlight.delete(key);
  }
};

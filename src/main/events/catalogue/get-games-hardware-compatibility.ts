import type { HardwareCompatibilityVerdict, SteamAppDetails } from "@types";
import { evaluateCompatibility, parseRequirements } from "@shared";
import {
  gameRequirementsCacheSublevel,
  gamesShopCacheSublevel,
  levelKeys,
  type GameRequirementsCacheEntry,
} from "@main/level";
import { getSteamAppDetails, logger } from "@main/services";
import { getSystemSpecs } from "@main/services/system-specs";

import { registerEvent } from "../register-event";

const CACHE_TTL_MS = 7 * 24 * 60 * 60 * 1000;
/** Steam's appdetails endpoint rate-limits hard, keep it gentle */
const MAX_CONCURRENT_REQUESTS = 4;
const MAX_GAMES_PER_CALL = 60;
/** A stalled Steam request must not keep the catalogue loading */
const STEAM_REQUEST_TIMEOUT_MS = 8_000;
/**
 * After this long, games still unchecked use the cache only (or end up
 * "unknown"), so one slow page never blocks the catalogue for long
 */
const CHECK_BUDGET_MS = 15_000;

/** Steam sends `[]` instead of an object when a platform has no requirements */
const getMinimum = (block: unknown): string => {
  if (!block || Array.isArray(block) || typeof block !== "object") return "";
  const minimum = (block as { minimum?: unknown }).minimum;
  return typeof minimum === "string" ? minimum : "";
};

const toCacheEntry = (
  details: Pick<SteamAppDetails, "pc_requirements" | "mac_requirements">
): GameRequirementsCacheEntry => ({
  pcMinimum: getMinimum(details.pc_requirements),
  macMinimum: getMinimum(details.mac_requirements),
  fetchedAt: Date.now(),
});

const cacheEntry = async (
  objectId: string,
  entry: GameRequirementsCacheEntry
) => {
  await gameRequirementsCacheSublevel.put(objectId, entry).catch((err) => {
    logger.error("Could not cache game requirements", err);
  });
  return entry;
};

const getRequirements = async (
  objectId: string,
  { allowNetwork }: { allowNetwork: boolean }
): Promise<GameRequirementsCacheEntry | null> => {
  const cached = await gameRequirementsCacheSublevel
    .get(objectId)
    .catch(() => undefined);
  // Entries written before the raw-HTML format are ignored
  const usable = cached && typeof cached.pcMinimum === "string" ? cached : null;
  if (usable && Date.now() - usable.fetchedAt < CACHE_TTL_MS) return usable;

  // The game page's English details have no fetch date, so they only fill
  // the first check. Once our own entry expires, Steam is asked again
  if (!usable) {
    const shopCache = await gamesShopCacheSublevel
      .get(levelKeys.gameShopCacheItem("steam", objectId, "english"))
      .catch(() => undefined);
    if (shopCache) return cacheEntry(objectId, toCacheEntry(shopCache));
  }

  if (!allowNetwork) return usable;

  const details = await getSteamAppDetails(objectId, "en", {
    timeoutMs: STEAM_REQUEST_TIMEOUT_MS,
  });

  // A failed or timed-out request (e.g. 429) is not cached so it is retried
  // next time; an expired entry is still better than nothing meanwhile
  if (!details) return usable;

  return cacheEntry(objectId, toCacheEntry(details));
};

const mapWithConcurrency = async <T, R>(
  items: T[],
  limit: number,
  fn: (item: T) => Promise<R>
): Promise<R[]> => {
  const results = new Array<R>(items.length);
  let next = 0;

  // Each worker takes the next item when it finishes one
  const worker = async (): Promise<void> => {
    if (next >= items.length) return;
    const index = next++;
    results[index] = await fn(items[index]);
    return worker();
  };

  await Promise.all(
    Array.from({ length: Math.min(limit, items.length) }, worker)
  );
  return results;
};

const getGamesHardwareCompatibility = async (
  _event: Electron.IpcMainInvokeEvent,
  objectIds: string[]
): Promise<Record<string, HardwareCompatibilityVerdict>> => {
  const ids = Array.from(new Set(objectIds))
    .filter((id) => /^\d+$/.test(id))
    .slice(0, MAX_GAMES_PER_CALL);

  const specs = await getSystemSpecs();
  const isMac = specs.platform === "darwin";
  const deadline = Date.now() + CHECK_BUDGET_MS;

  const verdicts = await mapWithConcurrency(
    ids,
    MAX_CONCURRENT_REQUESTS,
    async (objectId) => {
      const entry = await getRequirements(objectId, {
        allowNetwork: Date.now() < deadline,
      }).catch((err) => {
        logger.error("Could not get game requirements", err);
        return null;
      });

      // Windows games do not run natively on macOS, so only Mac requirements
      // count there. Linux runs them through Proton.
      const html = isMac ? entry?.macMinimum : entry?.pcMinimum;
      const requirements = html ? parseRequirements(html) : null;
      return [objectId, evaluateCompatibility(specs, requirements)] as const;
    }
  );

  return Object.fromEntries(verdicts);
};

registerEvent("getGamesHardwareCompatibility", getGamesHardwareCompatibility);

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

const getRequirements = async (
  objectId: string
): Promise<GameRequirementsCacheEntry | null> => {
  const cached = await gameRequirementsCacheSublevel
    .get(objectId)
    .catch(() => undefined);
  // Entries written before the raw-HTML format are ignored
  const usable = cached && typeof cached.pcMinimum === "string" ? cached : null;
  if (usable && Date.now() - usable.fetchedAt < CACHE_TTL_MS) return usable;

  // The game page may already have cached the English details
  const shopCache = await gamesShopCacheSublevel
    .get(levelKeys.gameShopCacheItem("steam", objectId, "english"))
    .catch(() => undefined);

  const details = shopCache ?? (await getSteamAppDetails(objectId, "en"));

  // A failed request (e.g. 429) is not cached so it is retried next time;
  // an expired entry is still better than nothing meanwhile
  if (!details) return usable;

  const entry = toCacheEntry(details);
  await gameRequirementsCacheSublevel.put(objectId, entry).catch((err) => {
    logger.error("Could not cache game requirements", err);
  });

  return entry;
};

const mapWithConcurrency = async <T, R>(
  items: T[],
  limit: number,
  fn: (item: T) => Promise<R>
): Promise<R[]> => {
  const results = new Array<R>(items.length);
  let next = 0;

  const worker = async () => {
    while (next < items.length) {
      const index = next++;
      results[index] = await fn(items[index]);
    }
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

  const verdicts = await mapWithConcurrency(
    ids,
    MAX_CONCURRENT_REQUESTS,
    async (objectId) => {
      const entry = await getRequirements(objectId).catch((err) => {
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

import { db } from "../level";
import { levelKeys } from "./keys";

/**
 * Raw minimum requirements HTML from Steam (English). Kept unparsed so parser
 * fixes apply right away instead of waiting for the cache to expire.
 */
export interface GameRequirementsCacheEntry {
  /** Windows minimum, also used on Linux (Proton) */
  pcMinimum: string;
  macMinimum: string;
  fetchedAt: number;
}

export const gameRequirementsCacheSublevel = db.sublevel<
  string,
  GameRequirementsCacheEntry
>(levelKeys.gameRequirementsCache, {
  valueEncoding: "json",
});

import { useEffect, useMemo, useRef, useState } from "react";

import type {
  CatalogueSearchResult,
  HardwareCompatibilityVerdict,
  HardwareFilterMode,
} from "@types";

/** Verdicts each mode hides; "unknown" always stays visible */
const HIDDEN_VERDICTS: Record<
  HardwareFilterMode,
  HardwareCompatibilityVerdict[]
> = {
  minimum: ["incompatible", "below_minimum"],
  relaxed: ["incompatible"],
};

/**
 * Checks the current page of results against the user's PC. Runs only while
 * the filter is on, and drops answers that arrive after the page changed.
 */
export function useHardwareCompatibility(
  results: CatalogueSearchResult[],
  enabled: boolean,
  mode: HardwareFilterMode
) {
  const [verdicts, setVerdicts] = useState<
    Record<string, HardwareCompatibilityVerdict>
  >({});
  const [isChecking, setIsChecking] = useState(false);
  const requestRef = useRef(0);

  const steamIds = useMemo(
    () =>
      results
        .filter((game) => game.shop === "steam")
        .map((game) => game.objectId),
    [results]
  );

  useEffect(() => {
    const requestId = ++requestRef.current;

    if (!enabled || steamIds.length === 0) {
      setIsChecking(false);
      return;
    }

    setIsChecking(true);

    window.electron
      .getGamesHardwareCompatibility(steamIds)
      .then((next) => {
        if (requestId !== requestRef.current) return;
        setVerdicts((current) => ({ ...current, ...next }));
      })
      .catch((err) => {
        console.error("Could not check hardware compatibility", err);
      })
      .finally(() => {
        if (requestId === requestRef.current) setIsChecking(false);
      });
  }, [steamIds, enabled]);

  const visibleResults = useMemo(() => {
    if (!enabled) return results;
    const hidden = HIDDEN_VERDICTS[mode];
    return results.filter((game) => {
      const verdict = verdicts[game.objectId];
      return !verdict || !hidden.includes(verdict);
    });
  }, [results, verdicts, enabled, mode]);

  // Hold the grid back until the current page has answers, so games that
  // will be hidden do not flash in first
  const isWaiting =
    enabled && isChecking && steamIds.some((id) => !(id in verdicts));

  return {
    verdicts,
    isWaiting,
    visibleResults,
    hiddenCount: results.length - visibleResults.length,
  };
}

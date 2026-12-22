import { useCallback, useEffect, useState } from "react";
import { logger } from "@renderer/logger";
import {
  ItunesBusyError,
  searchTracks,
  type MusicTrack,
} from "../widgets/itunes-api";

const DEBOUNCE_MS = 500;
const MIN_LENGTH = 2;

type SearchResult =
  { status: "ready"; tracks: MusicTrack[] } | { status: "busy" | "failed" };

export type TrackSearch = SearchResult | { status: "idle" | "loading" };

export function useTrackSearch(query: string) {
  const term = query.trim();
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState<{
    term: string;
    result: SearchResult;
  } | null>(null);

  useEffect(() => {
    if (term.length < MIN_LENGTH) return undefined;
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      searchTracks(term, controller.signal)
        .then((tracks) =>
          setResult({ term, result: { status: "ready", tracks } })
        )
        .catch((error: unknown) => {
          if (controller.signal.aborted) return;
          logger.error(error);
          const status = error instanceof ItunesBusyError ? "busy" : "failed";
          setResult({ term, result: { status } });
        });
    }, DEBOUNCE_MS);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [term, attempt]);

  const retry = useCallback(() => {
    setResult(null);
    setAttempt((count) => count + 1);
  }, []);

  let search: TrackSearch = { status: "loading" };
  if (term.length < MIN_LENGTH) search = { status: "idle" };
  else if (result?.term === term) search = result.result;

  return { search, retry };
}

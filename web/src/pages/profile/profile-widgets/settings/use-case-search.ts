import { useCallback, useEffect, useState } from "react";
import { logger } from "@renderer/logger";
import { searchGameCases, type CaseSearchEdge } from "../widgets/case/case-api";

const DEBOUNCE_MS = 300;

interface SearchState {
  key: string;
  status: "ready" | "failed";
  edges: CaseSearchEdge[];
  cursor: number | null;
}

/** Games with a case from the whole catalogue, popular ones first. */
export function useCaseSearch(query: string, platform: string) {
  const title = query.trim();
  const key = `${platform}:${title}`;
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState<SearchState | null>(null);
  const [loadingMore, setLoadingMore] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(
      () => {
        searchGameCases({
          title: title || undefined,
          platform: platform || undefined,
        })
          .then(({ edges, nextCursor }) => {
            if (cancelled) return;
            setResult({ key, status: "ready", edges, cursor: nextCursor });
          })
          .catch((error: unknown) => {
            logger.error(error);
            if (cancelled) return;
            setResult({ key, status: "failed", edges: [], cursor: null });
          });
      },
      title ? DEBOUNCE_MS : 0
    );
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [key, title, platform, attempt]);

  const current = result?.key === key ? result : null;

  const loadMore = async () => {
    if (!current?.cursor || loadingMore === key) return;
    setLoadingMore(key);
    try {
      const page = await searchGameCases({
        title: title || undefined,
        platform: platform || undefined,
        cursor: current.cursor,
      });
      setResult((state) => {
        if (state?.key !== key) return state;
        const seen = new Set(state.edges.map((edge) => edge.objectId));
        return {
          ...state,
          edges: [
            ...state.edges,
            ...page.edges.filter((edge) => !seen.has(edge.objectId)),
          ],
          cursor: page.nextCursor,
        };
      });
    } catch (error) {
      logger.error(error);
    } finally {
      setLoadingMore(null);
    }
  };

  const retry = useCallback(() => {
    setResult(null);
    setAttempt((count) => count + 1);
  }, []);

  return {
    status: current?.status ?? ("loading" as const),
    edges: current?.edges ?? [],
    hasMore: Boolean(current?.cursor),
    isLoadingMore: loadingMore === key,
    loadMore,
    retry,
  };
}

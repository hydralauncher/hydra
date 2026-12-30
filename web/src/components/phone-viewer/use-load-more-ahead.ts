import { useEffect, useRef } from "react";

import { isNearListEnd } from "./viewer-captures";

export function useLoadMoreAhead(
  index: number,
  length: number,
  onLoadMore?: () => unknown
) {
  const attemptRef = useRef<string | null>(null);
  const isNeeded = isNearListEnd(index, length);

  useEffect(() => {
    if (!isNeeded) attemptRef.current = null;
    const attempt = `${index}:${length}`;
    if (!isNeeded || !onLoadMore || attemptRef.current === attempt) return;
    attemptRef.current = attempt;
    onLoadMore();
  }, [index, isNeeded, length, onLoadMore]);
}

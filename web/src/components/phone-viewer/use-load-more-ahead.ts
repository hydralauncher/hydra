import { useEffect } from "react";

import { isNearListEnd } from "./viewer-captures";

export function useLoadMoreAhead(
  index: number,
  length: number,
  onLoadMore?: () => unknown
) {
  const isNeeded = isNearListEnd(index, length);
  useEffect(() => {
    if (isNeeded) onLoadMore?.();
  }, [isNeeded, length, onLoadMore]);
}

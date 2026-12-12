import { useCallback, useEffect, useRef } from "react";
import type { GameShop } from "@types";

import { prefetchGamePage } from "@renderer/platform/prefetch";

const HOVER_DELAY_MS = 120;

/**
 * The desktop app's hover prefetch: after the pointer rests 120ms on a game, its page's
 * details and art load into the same caches the page reads. Leaving earlier
 * cancels it.
 */
export function useHeroPrefetch(
  shop: GameShop | null | undefined,
  objectId: string | null | undefined
) {
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const cancel = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
  }, []);

  const onMouseEnter = useCallback(() => {
    if (!shop || !objectId) return;
    cancel();
    timer.current = setTimeout(() => {
      void prefetchGamePage(shop, objectId);
    }, HOVER_DELAY_MS);
  }, [cancel, shop, objectId]);

  useEffect(() => cancel, [cancel]);

  return { onMouseEnter, onMouseLeave: cancel };
}

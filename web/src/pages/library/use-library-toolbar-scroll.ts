import { useCallback, useEffect, useRef, useState } from "react";

// How far the page must scroll one way before the toolbar hides or comes
// back, so trackpad jitter doesn't flicker it.
const DIRECTION_THRESHOLD = 8;

const getStickyTop = (element: HTMLElement) =>
  Number.parseFloat(window.getComputedStyle(element).top) || 0;

/**
 * The library toolbar sticks under the app header. Once stuck it slides away
 * while the page scrolls down and comes back on the way up. `sentinelRef`
 * marks where the toolbar sits in the flow: an empty element right before it.
 */
export function useLibraryToolbarScroll(canHide: boolean) {
  const sentinelRef = useRef<HTMLDivElement>(null);
  const toolbarRef = useRef<HTMLDivElement>(null);
  const [state, setState] = useState({ isStuck: false, isHidden: false });

  useEffect(() => {
    const sentinel = sentinelRef.current;
    const toolbar = toolbarRef.current;
    if (!sentinel || !toolbar) return;

    let lastY = window.scrollY;
    let isHidden = false;
    let frame = 0;

    const update = () => {
      frame = 0;
      const y = window.scrollY;
      const isStuck =
        sentinel.getBoundingClientRect().top < getStickyTop(toolbar);

      if (!canHide || !isStuck) {
        isHidden = false;
        lastY = y;
      } else if (y - lastY > window.innerHeight) {
        // A jump down, not a scroll (Back restoring the position): leave the
        // toolbar where it is.
        lastY = y;
      } else if (y - lastY > DIRECTION_THRESHOLD) {
        isHidden = true;
        lastY = y;
      } else if (lastY - y > DIRECTION_THRESHOLD) {
        isHidden = false;
        lastY = y;
      }

      setState((previous) =>
        previous.isStuck === isStuck && previous.isHidden === isHidden
          ? previous
          : { isStuck, isHidden }
      );
    };

    const scheduleUpdate = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };

    update();
    window.addEventListener("scroll", scheduleUpdate, { passive: true });
    window.addEventListener("resize", scheduleUpdate);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", scheduleUpdate);
      window.removeEventListener("resize", scheduleUpdate);
    };
  }, [canHide]);

  /**
   * Brings the list back to its first row, leaving the toolbar where it is
   * (stuck, if it was), so an open menu stays under its button.
   */
  const scrollToListStart = useCallback(() => {
    const sentinel = sentinelRef.current;
    const toolbar = toolbarRef.current;
    if (!sentinel || !toolbar) return;

    const top =
      sentinel.getBoundingClientRect().top +
      window.scrollY -
      getStickyTop(toolbar);
    if (window.scrollY > top) {
      window.scrollTo({ top: Math.max(0, top), behavior: "instant" });
    }
  }, []);

  return { sentinelRef, toolbarRef, scrollToListStart, ...state };
}

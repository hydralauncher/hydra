import { useLayoutEffect, type RefObject } from "react";

const CONTENT = ':scope > :not([class*="widget-frame__"])';

export function useStillContent(
  frameRef: RefObject<HTMLElement | null>,
  isStill: boolean
) {
  useLayoutEffect(() => {
    const frame = frameRef.current;
    if (!frame || !isStill) return;
    const setInert = (inert: boolean) => {
      for (const content of frame.querySelectorAll<HTMLElement>(CONTENT))
        content.inert = inert;
    };
    const hold = () => setInert(true);
    hold();
    const observer = new MutationObserver(hold);
    observer.observe(frame, { childList: true });
    return () => {
      observer.disconnect();
      setInert(false);
    };
  }, [frameRef, isStill]);
}

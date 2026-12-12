import { useEffect, useState } from "react";

/**
 * True while a `position: sticky` element rests at its `top` offset, which
 * means the page has scrolled past where it would sit on its own.
 */
export function useStuck(element: HTMLElement | null) {
  const [isStuck, setIsStuck] = useState(false);

  useEffect(() => {
    if (!element || typeof IntersectionObserver === "undefined") return;

    // A root that starts 1px below the sticky offset: the element only
    // crosses that line while it is stuck.
    const top = Number.parseFloat(getComputedStyle(element).top) || 0;
    const observer = new IntersectionObserver(
      ([entry]) => {
        const rootTop = entry.rootBounds?.top ?? top + 1;
        setIsStuck(
          entry.intersectionRatio < 1 && entry.boundingClientRect.top < rootTop
        );
      },
      { rootMargin: `-${top + 1}px 0px 0px 0px`, threshold: 1 }
    );

    observer.observe(element);
    return () => observer.disconnect();
  }, [element]);

  return isStuck;
}

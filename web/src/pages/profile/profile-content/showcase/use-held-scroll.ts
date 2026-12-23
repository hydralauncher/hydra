import { useLayoutEffect, useRef } from "react";

export function useHeldScroll(tab: string) {
  const panelsRef = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const panels = panelsRef.current;
    if (!panels) return;
    const top = panels.getBoundingClientRect().top;
    panels.style.minHeight = `${Math.max(0, window.innerHeight - top)}px`;
  }, [tab]);

  return panelsRef;
}

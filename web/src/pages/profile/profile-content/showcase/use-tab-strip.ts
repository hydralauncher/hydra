import { useCallback, useLayoutEffect, useRef } from "react";

const ACTIVE_TAB_MARGIN_PX = 24;

export function useTabStrip<T extends HTMLElement = HTMLElement>(
  content: string
) {
  const navRef = useRef<T>(null);

  const markCutEdges = useCallback(() => {
    const nav = navRef.current;
    if (!nav) return;
    const end = nav.scrollWidth - nav.clientWidth;
    nav.toggleAttribute("data-cut-start", nav.scrollLeft > 1);
    nav.toggleAttribute("data-cut-end", nav.scrollLeft < end - 1);
  }, []);

  const revealActiveTab = useCallback(() => {
    const nav = navRef.current;
    const tab = nav?.querySelector<HTMLElement>(
      "[aria-current], [aria-selected=true]"
    );
    if (!nav || !tab) return;
    const navBox = nav.getBoundingClientRect();
    const tabBox = tab.getBoundingClientRect();
    const before = tabBox.left - navBox.left - ACTIVE_TAB_MARGIN_PX;
    const after = tabBox.right - navBox.right + ACTIVE_TAB_MARGIN_PX;
    if (before < 0) nav.scrollLeft += before;
    else if (after > 0) nav.scrollLeft += after;
  }, []);

  useLayoutEffect(() => {
    const nav = navRef.current;
    if (!nav) return undefined;
    const observer = new ResizeObserver(() => {
      revealActiveTab();
      markCutEdges();
    });
    observer.observe(nav);
    return () => observer.disconnect();
  }, [markCutEdges, revealActiveTab]);

  useLayoutEffect(() => {
    revealActiveTab();
    markCutEdges();
  }, [content, markCutEdges, revealActiveTab]);

  return { navRef, markCutEdges };
}

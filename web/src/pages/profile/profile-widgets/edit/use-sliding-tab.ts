import { useCallback, useEffect, useLayoutEffect, useRef } from "react";

export function useSlidingTab(selected: string) {
  const listRef = useRef<HTMLDivElement>(null);
  const pillRef = useRef<HTMLSpanElement>(null);
  const isPlaced = useRef(false);

  const place = useCallback((slides: boolean) => {
    const pill = pillRef.current;
    const tab = listRef.current?.querySelector<HTMLElement>(
      '[aria-selected="true"]'
    );
    if (!pill || !tab) return;
    pill.style.transition = slides ? "" : "none";
    pill.style.width = `${tab.offsetWidth}px`;
    pill.style.transform = `translateX(${tab.offsetLeft}px)`;
  }, []);

  useLayoutEffect(() => {
    place(isPlaced.current);
    isPlaced.current = true;
  }, [place, selected]);

  useEffect(() => {
    const list = listRef.current;
    if (!list) return undefined;
    let width = list.offsetWidth;
    const observer = new ResizeObserver(() => {
      if (list.offsetWidth === width) return;
      width = list.offsetWidth;
      place(false);
    });
    observer.observe(list);
    return () => observer.disconnect();
  }, [place]);

  return { listRef, pillRef };
}

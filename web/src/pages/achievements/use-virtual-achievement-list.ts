import { useLayoutEffect, useRef, useState } from "react";
import { useWindowVirtualizer } from "@tanstack/react-virtual";

const ESTIMATED_ROW_HEIGHT = 92;
const ESTIMATED_SET_HEADER_HEIGHT = 56;
const LIST_PADDING = 16;
const ROW_GAP = 8;
const OVERSCAN = 8;

/**
 * Virtualizes an achievement list against the document scroll, like the rest
 * of the app: the page scrolls, not a box inside it. The list starts below
 * the hero and the toolbar, so its offset from the top of the document is the
 * scroll margin; it is measured again whenever the layout above it changes.
 */
export function useVirtualAchievementList({
  count,
  getItemKey,
  isSetHeader,
}: {
  count: number;
  getItemKey: (index: number) => string;
  isSetHeader: (index: number) => boolean;
}) {
  const listRef = useRef<HTMLUListElement | null>(null);
  const [scrollMargin, setScrollMargin] = useState(0);

  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;

    const measure = () => {
      const next = Math.round(
        list.getBoundingClientRect().top + window.scrollY
      );
      setScrollMargin((previous) => (previous === next ? previous : next));
    };

    measure();

    // The hero art, the toolbar wrapping onto more lines and the page
    // container resizing (sidebar, window) all move the list.
    const observer = new ResizeObserver(measure);
    observer.observe(document.body);
    const queryContainer = list.closest<HTMLElement>(".container");
    if (queryContainer) observer.observe(queryContainer);
    let previous = list.previousElementSibling;
    while (previous) {
      observer.observe(previous);
      previous = previous.previousElementSibling;
    }

    return () => observer.disconnect();
  }, [count]);

  const virtualizer = useWindowVirtualizer({
    count,
    getItemKey,
    estimateSize: (index) =>
      isSetHeader(index) ? ESTIMATED_SET_HEADER_HEIGHT : ESTIMATED_ROW_HEIGHT,
    overscan: OVERSCAN,
    scrollMargin,
    paddingStart: LIST_PADDING,
    gap: ROW_GAP,
  });

  const getRowProps = (index: number, start: number) => ({
    "data-index": index,
    ref: virtualizer.measureElement,
    style: {
      position: "absolute" as const,
      top: 0,
      left: 0,
      right: 0,
      transform: `translateY(${start - scrollMargin}px)`,
    },
  });

  return { listRef, virtualizer, getRowProps };
}

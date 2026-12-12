import { useLayoutEffect, useState } from "react";
import InfiniteScrollList, {
  type Props as InfiniteScrollProps,
} from "react-infinite-scroll-component";

/**
 * The desktop app loads the next page once the view reaches `scrollThreshold` of the
 * whole scroll height (0.9: the last tenth of the list), and so did
 * react-infinite-scroll-component 6. Version 7 reads a number as a share of
 * the scroll box's own height instead, and checks only when its end crosses
 * that line. This hands it the old distance in pixels, measured again
 * whenever the list grows, which also makes it check again.
 */
export function InfiniteScroll({
  scrollThreshold = 0.8,
  ...props
}: InfiniteScrollProps) {
  const [distance, setDistance] = useState<string | null>(null);
  const { dataLength, scrollableTarget } = props;

  useLayoutEffect(() => {
    if (typeof scrollThreshold !== "number") return;
    const target =
      typeof scrollableTarget === "string"
        ? document.getElementById(scrollableTarget)
        : (scrollableTarget ?? document.documentElement);
    if (!target) return;
    const pixels = Math.ceil((1 - scrollThreshold) * target.scrollHeight);
    setDistance(`${Math.max(pixels, 0)}px`);
  }, [dataLength, scrollableTarget, scrollThreshold]);

  return (
    <InfiniteScrollList
      {...props}
      scrollThreshold={
        typeof scrollThreshold === "number"
          ? (distance ?? scrollThreshold)
          : scrollThreshold
      }
    />
  );
}

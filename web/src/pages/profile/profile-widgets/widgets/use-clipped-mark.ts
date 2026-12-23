import { useCallback, useEffect, useLayoutEffect, useRef } from "react";

const LINE_TOLERANCE = 0.15;

export function useClippedMark<T extends HTMLElement>(content: string) {
  const ref = useRef<T>(null);

  const mark = useCallback(() => {
    const element = ref.current;
    if (!element) return;
    const lineHeight = parseFloat(getComputedStyle(element).lineHeight);
    element.toggleAttribute(
      "data-clipped",
      element.scrollHeight - element.clientHeight > lineHeight * LINE_TOLERANCE
    );
  }, []);

  useLayoutEffect(mark, [mark, content]);

  useEffect(() => {
    if (!ref.current) return undefined;
    const observer = new ResizeObserver(mark);
    observer.observe(ref.current);
    document.fonts.addEventListener("loadingdone", mark);
    return () => {
      observer.disconnect();
      document.fonts.removeEventListener("loadingdone", mark);
    };
  }, [mark]);

  return ref;
}

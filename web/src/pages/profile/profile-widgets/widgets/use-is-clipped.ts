import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useState,
  type RefObject,
} from "react";

const LINE_TOLERANCE = 0.15;

export function useIsClipped(
  ref: RefObject<HTMLElement | null>,
  content: string
) {
  const [isClipped, setIsClipped] = useState(false);

  const measure = useCallback(() => {
    const element = ref.current;
    if (!element) return;
    const lineHeight = Number.parseFloat(getComputedStyle(element).lineHeight);
    setIsClipped(
      element.scrollHeight - element.clientHeight > lineHeight * LINE_TOLERANCE
    );
  }, [ref]);

  useLayoutEffect(measure, [measure, content]);

  useEffect(() => {
    if (!ref.current) return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(ref.current);
    document.fonts.addEventListener("loadingdone", measure);
    return () => {
      observer.disconnect();
      document.fonts.removeEventListener("loadingdone", measure);
    };
  }, [ref, measure]);

  return isClipped;
}

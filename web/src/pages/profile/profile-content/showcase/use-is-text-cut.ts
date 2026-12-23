import { useCallback, useLayoutEffect, useState } from "react";
import type { RefObject } from "react";

const ROUNDING_PX = 1;

export function useIsTextCut(
  textRef: RefObject<HTMLElement | null>,
  buttonRef: RefObject<HTMLElement | null>,
  text: string,
  isMeasured: boolean
) {
  const [isCut, setIsCut] = useState(false);

  const measure = useCallback(() => {
    const element = textRef.current;
    if (!element) return;
    const button = buttonRef.current;
    const isButtonInUse =
      button !== null &&
      button === document.activeElement &&
      button.matches(":focus-visible");
    setIsCut(
      isButtonInUse || element.scrollHeight > element.clientHeight + ROUNDING_PX
    );
  }, [buttonRef, textRef]);

  useLayoutEffect(() => {
    const element = textRef.current;
    if (!isMeasured || !element) return undefined;

    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    document.fonts.addEventListener("loadingdone", measure);
    return () => {
      observer.disconnect();
      document.fonts.removeEventListener("loadingdone", measure);
    };
  }, [isMeasured, measure, text, textRef]);

  return { isCut, measure };
}

import { useLayoutEffect, type RefObject } from "react";
import { focusWithinIfLost } from "../../focus-if-lost";

export function useFocusHandover(
  buttonRef: RefObject<HTMLButtonElement | null>,
  rowRef: RefObject<HTMLElement | null> | undefined
) {
  useLayoutEffect(() => {
    const button = buttonRef.current;
    if (!button || !rowRef) return undefined;

    return () => {
      if (document.activeElement !== button) return;
      const row = rowRef.current;
      queueMicrotask(() => focusWithinIfLost(row));
    };
  });
}

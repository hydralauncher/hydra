import { useLayoutEffect } from "react";

let locks = 0;
let previousOverflow = "";

export function useScrollLock() {
  useLayoutEffect(() => {
    const root = document.documentElement;
    if (locks === 0) {
      previousOverflow = root.style.overflow;
      root.style.overflow = "hidden";
    }
    locks += 1;
    return () => {
      locks -= 1;
      if (locks === 0) root.style.overflow = previousOverflow;
    };
  }, []);
}

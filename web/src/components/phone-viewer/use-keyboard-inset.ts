import { useEffect, type RefObject } from "react";

export function useKeyboardInset(rootRef: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const viewport = window.visualViewport;
    const root = rootRef.current;
    if (!viewport || !root) return;

    const update = () => {
      const covered =
        root.getBoundingClientRect().bottom -
        viewport.offsetTop -
        viewport.height;
      const inset = viewport.scale > 1.01 ? 0 : Math.max(0, covered);
      root.style.setProperty("--keyboard-inset", `${Math.round(inset)}px`);
    };
    update();
    viewport.addEventListener("resize", update);
    viewport.addEventListener("scroll", update);
    return () => {
      viewport.removeEventListener("resize", update);
      viewport.removeEventListener("scroll", update);
    };
  }, [rootRef]);
}

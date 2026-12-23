import { useEffect, type RefObject } from "react";

const SCROLLABLE = new Set(["auto", "scroll"]);

function canScroll(element: Element, deltaY: number) {
  const room = element.scrollHeight - element.clientHeight;
  if (room < 1 || !SCROLLABLE.has(getComputedStyle(element).overflowY)) {
    return false;
  }
  return deltaY < 0 ? element.scrollTop > 0 : element.scrollTop < room - 1;
}

export function useContainedWheel(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const root = ref.current;
    if (!root) return undefined;
    const onWheel = (event: WheelEvent) => {
      if (event.ctrlKey || event.deltaY === 0) return;
      let element = event.target instanceof Element ? event.target : null;
      while (element && element !== root) {
        if (canScroll(element, event.deltaY)) return;
        element = element.parentElement;
      }
      event.preventDefault();
    };
    root.addEventListener("wheel", onWheel, { passive: false });
    return () => root.removeEventListener("wheel", onWheel);
  }, [ref]);
}

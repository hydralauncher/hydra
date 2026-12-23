import { useEffect, useLayoutEffect, type RefObject } from "react";

const MARGIN = 8;

function keepInside(popover: HTMLElement | null) {
  const area = popover?.closest(".edit-layer")?.getBoundingClientRect();
  if (!popover || !area) return;
  popover.style.setProperty("--shift", "0px");
  const rect = popover.getBoundingClientRect();
  const half = popover.offsetWidth / 2;
  const middle = rect.left + rect.width / 2;
  const right = Math.min(middle, area.right - MARGIN - half);
  const inside = Math.max(right, area.left + MARGIN + half);
  popover.style.setProperty("--shift", `${Math.round(inside - middle)}px`);
}

export function useKeepInside(
  ref: RefObject<HTMLElement | null>,
  open: boolean
) {
  useLayoutEffect(() => keepInside(ref.current));

  useEffect(() => {
    const area = ref.current?.closest(".edit-layer");
    if (!open || !area) return;
    const observer = new ResizeObserver(() => keepInside(ref.current));
    observer.observe(area);
    return () => observer.disconnect();
  }, [open, ref]);
}

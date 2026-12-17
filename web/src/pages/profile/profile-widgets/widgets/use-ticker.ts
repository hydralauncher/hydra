import { useEffect, useState } from "react";

const TICKER_GAP = 28;
const PIXELS_PER_SECOND = 12;

export function useTicker<T extends HTMLElement>() {
  const [viewport, setViewport] = useState<T | null>(null);
  const [run, setRun] = useState<{ distance: number; seconds: number } | null>(
    null,
  );

  useEffect(() => {
    if (!viewport) return undefined;
    const check = () => {
      const text = viewport.querySelector("p");
      if (!text) return;
      const overflows = text.offsetHeight > viewport.clientHeight + 2;
      const distance = text.offsetHeight + TICKER_GAP;
      setRun(
        overflows
          ? { distance, seconds: Math.round(distance / PIXELS_PER_SECOND) }
          : null,
      );
    };
    const observer = new ResizeObserver(check);
    observer.observe(viewport);
    const text = viewport.querySelector("p");
    if (text) observer.observe(text);
    check();
    return () => observer.disconnect();
  }, [viewport]);

  return [setViewport, run] as const;
}

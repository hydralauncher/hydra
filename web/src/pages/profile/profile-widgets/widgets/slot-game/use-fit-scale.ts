import { useLayoutEffect, useState, type RefObject } from "react";

const SCALE_EPSILON = 0.0005;

export interface FitScale {
  k: number;
  w: number;
  h: number;
}

export function useFitScale(
  outerRef: RefObject<HTMLElement | null>,
  designWidth: number,
  designHeight: number,
  maxScale: number
): FitScale | null {
  const [fit, setFit] = useState<FitScale | null>(null);

  useLayoutEffect(() => {
    const outer = outerRef.current;
    if (!outer) return;
    const measure = () => {
      const width = outer.clientWidth;
      const height = outer.clientHeight;
      if (!width || !height) return;
      const k = Math.min(width / designWidth, height / designHeight, maxScale);
      setFit((current) =>
        current &&
        Math.abs(current.k - k) < SCALE_EPSILON &&
        current.w === width &&
        current.h === height
          ? current
          : { k, w: width, h: height }
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(outer);
    return () => observer.disconnect();
  }, [outerRef, designWidth, designHeight, maxScale]);

  return fit;
}

import { useLayoutEffect, useState, type RefObject } from "react";

const SCALE_EPSILON = 0.0005;

export interface CardFit {
  k: number;
  w: number;
  h: number;
}

export function useCardFit(
  outerRef: RefObject<HTMLElement | null>,
  cardRef: RefObject<HTMLElement | null>,
  maxScale: number
): CardFit | null {
  const [fit, setFit] = useState<CardFit | null>(null);

  useLayoutEffect(() => {
    const outer = outerRef.current;
    const card = cardRef.current;
    if (!outer || !card) return;
    const measure = () => {
      const w = outer.clientWidth;
      const h = outer.clientHeight;
      const cardWidth = card.offsetWidth;
      const cardHeight = card.offsetHeight;
      if (!w || !h || !cardWidth || !cardHeight) return;
      const k = Math.min(w / cardWidth, h / cardHeight, maxScale);
      setFit((current) =>
        current &&
        Math.abs(current.k - k) < SCALE_EPSILON &&
        current.w === w &&
        current.h === h
          ? current
          : { k, w, h }
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(outer);
    observer.observe(card);
    return () => observer.disconnect();
  }, [outerRef, cardRef, maxScale]);

  return fit;
}

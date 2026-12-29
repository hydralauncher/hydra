import { useEffect, useRef } from "react";
import type { ShopItem } from "../catalogue/shop-model";

export interface SceneProps {
  isActive: boolean;
  width: number;
  items: readonly ShopItem[];
}

export const SCENE_HEIGHT = 452;

const MIN_SIDE_GAP = 32;
const HALF_CONTENT_WIDTH = 608;
const HALF_COLUMN_GAP = 20;
const ART_COLUMN_MIDDLE = 0.75;
const TEXT_WIDTH = 418;

export const contentLeft = (width: number) =>
  Math.max(MIN_SIDE_GAP, width / 2 - HALF_CONTENT_WIDTH);

export const artLeft = (width: number, artWidth: number) => {
  const left = contentLeft(width);
  const middle =
    left + (width - 2 * left) * ART_COLUMN_MIDDLE + HALF_COLUMN_GAP / 2;
  return Math.max(left + TEXT_WIDTH, middle - artWidth / 2);
};

export const easeStep = (value: number) => {
  const k = Math.min(1, Math.max(0, value));
  return k < 0.5 ? 8 * k ** 4 : 1 - (-2 * k + 2) ** 4 / 2;
};

export const fillScene = (
  items: readonly ShopItem[],
  total: number,
  groupSize: number
) => {
  const count = items.length;
  if (count >= total) return items.slice(0, total);
  const shift = groupSize % count === 0 ? Math.floor(count / 2) : 0;
  return Array.from(
    { length: total },
    (_, index) => items[(index + Math.floor(index / groupSize) * shift) % count]
  );
};

const MAX_FRAME_S = 0.05;

export function useScene(isActive: boolean, draw: (seconds: number) => void) {
  const drawRef = useRef(draw);
  const timeRef = useRef(0);

  useEffect(() => {
    drawRef.current = draw;
    draw(timeRef.current);
  }, [draw]);

  useEffect(() => {
    if (!isActive) return undefined;
    let frame = 0;
    let last = performance.now();
    const step = (now: number) => {
      const elapsed = Math.max(0, (now - last) / 1000);
      timeRef.current += Math.min(MAX_FRAME_S, elapsed);
      last = now;
      drawRef.current(timeRef.current);
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [isActive]);
}

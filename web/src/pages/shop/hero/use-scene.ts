import { useEffect, useRef } from "react";
import { useReducedMotion } from "@renderer/hooks";

export interface SceneProps {
  isActive: boolean;
  width: number;
}

export const SCENE_HEIGHT = 452;

const MIN_SIDE_GAP = 32;
const HALF_CONTENT_WIDTH = 608;

export const contentLeft = (width: number) =>
  Math.max(MIN_SIDE_GAP, width / 2 - HALF_CONTENT_WIDTH);

export const easeStep = (value: number) => {
  const k = Math.min(1, Math.max(0, value));
  return k < 0.5 ? 8 * k ** 4 : 1 - (-2 * k + 2) ** 4 / 2;
};

const MAX_FRAME_S = 0.05;

export function useScene(isActive: boolean, draw: (seconds: number) => void) {
  const isMotionReduced = useReducedMotion();
  const drawRef = useRef(draw);
  const timeRef = useRef(0);

  useEffect(() => {
    drawRef.current = draw;
    draw(timeRef.current);
  }, [draw]);

  useEffect(() => {
    if (!isActive || isMotionReduced) return undefined;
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
  }, [isActive, isMotionReduced]);
}

import { useLayoutEffect, useRef } from "react";
import {
  getFirePalette,
  getStreakStageIndex,
} from "@renderer/components/gamification";
import { prepareCrispCanvas } from "@renderer/components/gamification/pixel-art";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import {
  FLAME_GRID,
  FLAME_TIERS,
  flamePixels,
} from "../profile-widgets/widgets/streak-flame-art";

const FLAME_SIZE_PX = 20;
const FRAME_MS = 125;

export function ShowcaseFlame({
  days,
  tint = getFirePalette(days).mid,
}: Readonly<{ days: number; tint?: string }>) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const isMotionReduced = useReducedMotion();
  const tier = FLAME_TIERS[getStreakStageIndex(days)];

  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return undefined;
    const { context, unit } = prepareCrispCanvas(
      canvas,
      FLAME_GRID,
      FLAME_SIZE_PX
    );
    if (!context) return undefined;

    const cellSize = Math.ceil(unit);
    let frame = 0;

    const draw = () => {
      context.clearRect(0, 0, canvas.width, canvas.height);
      flamePixels(tier, frame, tint).forEach((color, key) => {
        const [x, y] = key.split(",").map(Number);
        context.fillStyle = color;
        context.fillRect(
          Math.round(x * unit),
          Math.round(y * unit),
          cellSize,
          cellSize
        );
      });
    };

    draw();
    if (!tier.flicker || isMotionReduced) return undefined;

    let isInView = false;
    let timer: number | undefined;

    const stop = () => {
      window.clearInterval(timer);
      timer = undefined;
    };
    const update = () => {
      if (!isInView || document.hidden) {
        stop();
        return;
      }
      timer ??= window.setInterval(() => {
        frame++;
        draw();
      }, FRAME_MS);
    };

    const observer = new IntersectionObserver((entries) => {
      isInView = entries[entries.length - 1].isIntersecting;
      update();
    });
    observer.observe(canvas);
    document.addEventListener("visibilitychange", update);

    return () => {
      stop();
      observer.disconnect();
      document.removeEventListener("visibilitychange", update);
    };
  }, [isMotionReduced, tier, tint]);

  return <canvas ref={canvasRef} aria-hidden="true" />;
}

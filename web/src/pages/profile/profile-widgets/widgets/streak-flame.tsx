import { useEffect, useRef } from "react";
import { prefersReducedMotion } from "@renderer/components/gamification/gamification-colors";
import { prepareCrispCanvas } from "@renderer/components/gamification/pixel-art";
import { getStreakStageIndex } from "@renderer/components/gamification/streak-stages";
import { FLAME_GRID, FLAME_TIERS, flamePixels } from "./streak-flame-art";

const FRAME_MS = 125;

interface StreakFlameProps {
  days: number;
  size: number;
  accent: string;
}

export function StreakFlame({
  days,
  size,
  accent,
}: Readonly<StreakFlameProps>) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return undefined;
    const tier = FLAME_TIERS[getStreakStageIndex(days)];
    const draw = (frame: number) => {
      const { context, unit } = prepareCrispCanvas(canvas, FLAME_GRID, size);
      if (!context) return;
      flamePixels(tier, frame, accent).forEach((color, key) => {
        const [x, y] = key.split(",").map(Number);
        context.fillStyle = color;
        context.fillRect(
          Math.round(x * unit),
          Math.round(y * unit),
          Math.ceil(unit),
          Math.ceil(unit)
        );
      });
    };
    draw(0);
    if (!tier.flicker || prefersReducedMotion()) return undefined;
    let frame = 0;
    const timer = window.setInterval(() => draw(++frame), FRAME_MS);
    return () => window.clearInterval(timer);
  }, [days, size, accent]);

  return <canvas ref={canvasRef} className="streak__canvas" aria-hidden />;
}

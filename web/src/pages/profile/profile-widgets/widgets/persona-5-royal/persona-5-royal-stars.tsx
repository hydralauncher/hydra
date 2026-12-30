import { useEffect, useRef } from "react";
import cn from "classnames";
import { useGame } from "./persona-5-royal-game";
import type { Star } from "./persona-5-royal-names";

const WALL = { w: 1280, h: 720 };
const FRAME_MS = 40;
const BAND_PX = 12.4;
const BAND_SECONDS = 1.47;
const BANDS = 7;
const PHASE_STEP = 0.37;
const INNER_RADIUS = 0.5;
const COVER_BANDS = 2.2;
const MAX_PIXEL_RATIO = 2;
const LIGHT = "#d0d0d0";
const DARK = "#000000";
const GRAY = "#686868";

const POINTS = Array.from({ length: 10 }, (_, index) => {
  const angle = -Math.PI / 2 + (index * Math.PI) / 5;
  const radius = index % 2 ? INNER_RADIUS : 1;
  return [Math.cos(angle) * radius, Math.sin(angle) * radius] as const;
});

export const STAR_PATH = `${POINTS.map(
  ([x, y], index) => `${index ? "L" : "M"}${x.toFixed(3)} ${y.toFixed(3)}`
).join("")}Z`;

interface Burst {
  x: number;
  y: number;
  band: number;
  bands: number;
  phase: number;
  color: string;
  points: readonly (readonly [number, number])[];
}

interface Wall {
  w: number;
  h: number;
  x: number;
  y: number;
  scale: number;
}

function placeBursts(stars: readonly Star[], wall: Wall): Burst[] {
  const bursts = stars
    .map(([x, y, isGray, size, angle], index): Burst => {
      const turn = (-angle * Math.PI) / 180;
      const cos = Math.cos(turn);
      const sin = Math.sin(turn);
      return {
        x: x * WALL.w * wall.scale - wall.x,
        y: y * WALL.h * wall.scale - wall.y,
        band: BAND_PX * size * wall.scale,
        bands: BANDS,
        phase: (index * PHASE_STEP) % 2,
        color: isGray ? DARK : GRAY,
        points: POINTS.map(([a, b]) => [cos * a - sin * b, sin * a + cos * b]),
      };
    })
    .filter(({ x, y, band }) => {
      const reach = band * BANDS;
      return (
        x > -reach && x < wall.w + reach && y > -reach && y < wall.h + reach
      );
    })
    .reverse();
  const [first] = bursts;
  if (!first) return bursts;
  const bands = Math.ceil((COVER_BANDS * (wall.w + wall.h)) / first.band);
  return [{ ...first, bands }, ...bursts];
}

function drawBurst(
  context: CanvasRenderingContext2D,
  burst: Burst,
  seconds: number
) {
  const flow = (seconds / BAND_SECONDS + burst.phase) % 2;
  const outer = Math.floor(burst.bands + flow);
  const trace = (radius: number) => {
    burst.points.forEach(([x, y], index) => {
      const place = [burst.x + x * radius, burst.y + y * radius] as const;
      if (index) context.lineTo(...place);
      else context.moveTo(...place);
    });
    context.closePath();
  };
  context.fillStyle = outer % 2 ? burst.color : LIGHT;
  context.beginPath();
  trace(burst.bands * burst.band);
  context.fill();
  context.fillStyle = outer % 2 ? LIGHT : burst.color;
  context.beginPath();
  for (let band = outer; band > flow; band -= 1) {
    trace((band - flow) * burst.band);
  }
  context.fill("evenodd");
}

export function StarWall({
  w,
  h,
  x = 0,
  y = 0,
  coverW = w,
  coverH = h,
  zoom = 1,
  className,
}: Readonly<{
  w: number;
  h: number;
  x?: number;
  y?: number;
  coverW?: number;
  coverH?: number;
  zoom?: number;
  className?: string;
}>) {
  const ref = useRef<HTMLCanvasElement>(null);
  const { names, scale } = useGame();
  const { stars } = names;

  useEffect(() => {
    const canvas = ref.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;
    const ratio = Math.min(MAX_PIXEL_RATIO, window.devicePixelRatio * scale);
    canvas.width = Math.round(w * ratio);
    canvas.height = Math.round(h * ratio);
    const cover = Math.max(coverW / WALL.w, coverH / WALL.h) * zoom;
    const bursts = placeBursts(stars, {
      w,
      h,
      x: (WALL.w * cover - coverW) / 2 + x,
      y: (WALL.h * cover - coverH) / 2 + y,
      scale: cover,
    });
    const draw = (time: number) => {
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      bursts.forEach((burst) => drawBurst(context, burst, time / 1000));
    };
    draw(0);
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    let frame = 0;
    let last = 0;
    const tick = (time: number) => {
      frame = requestAnimationFrame(tick);
      if (time - last < FRAME_MS) return;
      last = time;
      draw(time);
    };
    let isVisible = false;
    const sync = () => {
      cancelAnimationFrame(frame);
      if (isVisible && !motion.matches) frame = requestAnimationFrame(tick);
    };
    const observer = new IntersectionObserver(([entry]) => {
      isVisible = entry.isIntersecting;
      sync();
    });
    observer.observe(canvas);
    motion.addEventListener("change", sync);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      motion.removeEventListener("change", sync);
    };
  }, [stars, w, h, x, y, coverW, coverH, zoom, scale]);

  return (
    <canvas
      ref={ref}
      className={cn("p5r-stars", className)}
      style={{ width: w, height: h }}
      aria-hidden="true"
    />
  );
}

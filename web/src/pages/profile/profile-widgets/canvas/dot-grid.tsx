import { useEffect, useRef, useState, type MutableRefObject } from "react";
import { createPortal } from "react-dom";
import {
  DOT_SIZE as SIZE,
  DOT_STEP as CELL,
  type DotField,
  type DotLight,
} from "./dot-field";
import { prefersReducedMotion } from "./drop-motion";
import {
  WAVE_SECONDS,
  smootherStep,
  waveOrigin,
  waveProgress,
  waveReach,
} from "./edit-wave";

const GAP = CELL - SIZE;
const BASE_ALPHA = 0.07;
const HOST_CLASS = "pw-dots-host";

function mountDots(canvas: HTMLCanvasElement) {
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  let width = 0;
  let height = 0;
  let points: number[] = [];
  let x0 = 0;
  let y0 = 0;
  let light: DotLight | null = null;
  let cx = 0;
  let cy = 0;
  let reach = 1;
  let start = 0;
  let raf = 0;
  let done = prefersReducedMotion();

  const measure = () => {
    const rect = canvas.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    width = Math.max(1, Math.round(rect.width));
    height = Math.max(1, Math.round(rect.height));
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const cols = Math.max(1, Math.floor((width + GAP) / CELL));
    const rows = Math.max(1, Math.floor((height + GAP) / CELL));
    x0 = (width - (cols * CELL - GAP)) / 2 + SIZE / 2;
    y0 = (height - (rows * CELL - GAP)) / 2 + SIZE / 2;
    points = [];
    for (let j = 0; j < rows; j++) {
      for (let i = 0; i < cols; i++) points.push(x0 + i * CELL, y0 + j * CELL);
    }
    const origin = waveOrigin(rect);
    cx = origin.x - rect.left;
    cy = origin.y - rect.top;
    reach = waveReach(origin, rect);
  };

  const draw = (now: number) => {
    ctx.clearRect(0, 0, width, height);
    const age = done ? Infinity : (now - start) / 1000;
    const band = CELL * 8;
    const front =
      age >= WAVE_SECONDS ? Infinity : band + waveProgress(age) * reach;
    for (let k = 0; k < points.length; k += 2) {
      const x = points[k];
      const y = points[k + 1];
      let scale = 1;
      let glow = 0;
      if (!done) {
        const reached = Math.min(
          1,
          Math.max(0, (front - Math.hypot(x - cx, y - cy)) / band)
        );
        if (reached <= 0) continue;
        scale = smootherStep(reached);
        glow = Math.sin(reached * Math.PI) * 0.6;
      }
      if (light) glow = Math.max(glow, light(x, y));
      const lit = Math.min(1, glow * 1.2);
      const radius = 0.5 * SIZE * scale * (1 + 0.8 * glow);
      if (glow > 0.02) {
        ctx.fillStyle = `rgba(255,255,255,${0.18 * glow})`;
        ctx.beginPath();
        ctx.arc(x, y, radius * 2.4, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.fillStyle = `rgba(255,255,255,${BASE_ALPHA + (1 - BASE_ALPHA) * lit})`;
      ctx.beginPath();
      ctx.arc(x, y, Math.max(0.2, radius), 0, Math.PI * 2);
      ctx.fill();
    }
  };

  const frame = (now: number) => {
    raf = 0;
    if (!start) start = now;
    draw(now);
    if ((now - start) / 1000 < WAVE_SECONDS) {
      raf = requestAnimationFrame(frame);
    } else {
      done = true;
      draw(now);
    }
  };

  const observer = new ResizeObserver(() => {
    measure();
    if (done) draw(0);
  });
  measure();
  observer.observe(canvas);
  if (done) draw(0);
  else raf = requestAnimationFrame(frame);

  const field: DotField = {
    place: () => {
      const { left, top } = canvas.getBoundingClientRect();
      return { left, top, x0, y0 };
    },
    light: (glow) => {
      light = glow;
      if (done) draw(0);
    },
  };
  const stop = () => {
    cancelAnimationFrame(raf);
    observer.disconnect();
  };
  return { field, stop };
}

interface DotGridProps {
  fieldRef: MutableRefObject<DotField | null>;
}

export function DotGrid({ fieldRef }: Readonly<DotGridProps>) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [host] = useState(() =>
    document.querySelector<HTMLElement>(".profile__wrapper")
  );

  useEffect(() => {
    host?.classList.add(HOST_CLASS);
    const canvas = ref.current;
    const dots = canvas ? mountDots(canvas) : null;
    fieldRef.current = dots?.field ?? null;
    return () => {
      dots?.stop();
      fieldRef.current = null;
      host?.classList.remove(HOST_CLASS);
    };
  }, [host, fieldRef]);

  return createPortal(
    <canvas className="widget-canvas__dots" ref={ref} aria-hidden="true" />,
    host ?? document.body
  );
}

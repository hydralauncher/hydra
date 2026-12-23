import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import cn from "classnames";
import { prefersReducedMotion } from "./drop-motion";

const SIZE = 3;
const GAP = 15;
const CELL = SIZE + GAP;
const BASE_ALPHA = 0.07;
const REVEAL = 1.2;
const HOST_CLASS = "pw-dots-host";

const TOGGLE_SELECTOR = "[data-widgets-toggle]";

/** The middle of the button that opened the editor, or of the canvas. */
const originIn = (canvas: DOMRect) => {
  for (const button of document.querySelectorAll(TOGGLE_SELECTOR)) {
    const rect = button.getBoundingClientRect();
    if (rect.width === 0) continue;
    return {
      x: rect.left + rect.width / 2 - canvas.left,
      y: rect.top + rect.height / 2 - canvas.top,
    };
  }
  return { x: canvas.width / 2, y: canvas.height / 2 };
};

const smootherStep = (t: number) => {
  const x = Math.min(1, Math.max(0, t));
  return x * x * x * (x * (x * 6 - 15) + 10);
};

const easeOutCubic = (t: number) => 1 - Math.pow(1 - t, 3);

function mountDots(canvas: HTMLCanvasElement, onRevealed: () => void) {
  const ctx = canvas.getContext("2d");
  if (!ctx) return () => undefined;
  let width = 0;
  let height = 0;
  let points: number[] = [];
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
    const x0 = (width - (cols * CELL - GAP)) / 2 + SIZE / 2;
    const y0 = (height - (rows * CELL - GAP)) / 2 + SIZE / 2;
    points = [];
    for (let j = 0; j < rows; j++) {
      for (let i = 0; i < cols; i++) points.push(x0 + i * CELL, y0 + j * CELL);
    }
    ({ x: cx, y: cy } = originIn(rect));
    reach =
      Math.hypot(Math.max(cx, width - cx), Math.max(cy, height - cy)) || 1;
  };

  const draw = (now: number) => {
    ctx.clearRect(0, 0, width, height);
    const age = done ? Infinity : (now - start) / 1000;
    const band = CELL * 8;
    const front =
      age >= REVEAL ? Infinity : band + easeOutCubic(age / REVEAL) * reach;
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
    if ((now - start) / 1000 < REVEAL) {
      raf = requestAnimationFrame(frame);
    } else {
      done = true;
      draw(now);
      onRevealed();
    }
  };

  const observer = new ResizeObserver(() => {
    measure();
    if (done) draw(0);
  });
  measure();
  observer.observe(canvas);
  if (done) {
    draw(0);
    onRevealed();
  } else {
    raf = requestAnimationFrame(frame);
  }

  return () => {
    cancelAnimationFrame(raf);
    observer.disconnect();
  };
}

interface DotGridProps {
  isShown: boolean;
}

export function DotGrid({ isShown }: Readonly<DotGridProps>) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [isRevealed, setIsRevealed] = useState(false);
  const [host] = useState(() =>
    document.querySelector<HTMLElement>(".container__content")
  );

  useEffect(() => {
    host?.classList.add(HOST_CLASS);
    const canvas = ref.current;
    const stop = canvas
      ? mountDots(canvas, () => setIsRevealed(true))
      : undefined;
    return () => {
      stop?.();
      host?.classList.remove(HOST_CLASS);
    };
  }, [host]);

  return createPortal(
    <canvas
      className={cn("widget-canvas__dots", {
        "widget-canvas__dots--idle": isRevealed && !isShown,
      })}
      ref={ref}
      aria-hidden="true"
    />,
    host ?? document.body
  );
}

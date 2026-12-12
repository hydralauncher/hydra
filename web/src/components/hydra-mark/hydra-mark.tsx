import { useEffect, useId, useRef } from "react";

import logoSvg from "@renderer/assets/hydra-logo.svg?raw";
import "./hydra-mark.scss";

/** hydra-logo.svg is 55x49 units. */
const LOGO_WIDTH = 55;
const LOGO_HEIGHT = 49;
const LOGO_PATHS = Array.from(logoSvg.matchAll(/\sd="([^"]+)"/g), (m) => m[1]);

const BASE_COLOR = "#018a85";
/** 20 fps, like the desktop app: the fastest blob crosses about 5px a second at 24px. */
const FRAME_MS = 50;

interface Blob {
  center: [number, number];
  radius: number;
  color: string;
  alpha: number;
  /** ax, ay (logo units), fx, fy (Hz), phase (radians) */
  drift: [number, number, number, number, number];
}

// Bottom to top: the installer video's deep teals, its cyans and its white
// highlight (crates/hydra-gpui/src/cloud_mark.rs).
const BLOBS: Blob[] = [
  {
    center: [10, 42],
    radius: 22,
    color: "#00605e",
    alpha: 1,
    drift: [14, 9, 0.09, 0.07, 0],
  },
  {
    center: [50, 44],
    radius: 18,
    color: "#00736b",
    alpha: 1,
    drift: [16, 11, 0.07, 0.11, 1.7],
  },
  {
    center: [42, 10],
    radius: 20,
    color: "#1cecdd",
    alpha: 1,
    drift: [15, 14, 0.12, 0.08, 3.1],
  },
  {
    center: [18, 18],
    radius: 14,
    color: "#67fcf7",
    alpha: 0.95,
    drift: [18, 13, 0.08, 0.13, 4.4],
  },
  {
    center: [30, 26],
    radius: 9,
    color: "#e5fffe",
    alpha: 0.9,
    drift: [13, 10, 0.15, 0.1, 2.2],
  },
];

const blobPosition = (blob: Blob, seconds: number): [number, number] => {
  const [ax, ay, fx, fy, phase] = blob.drift;
  return [
    blob.center[0] + ax * Math.sin(2 * Math.PI * fx * seconds + phase),
    blob.center[1] + ay * Math.sin(2 * Math.PI * fy * seconds + 1.3 * phase),
  ];
};

export interface HydraMarkProps {
  /** Hydra Cloud subscribers get the moving cloud colors. */
  cloud?: boolean;
  width?: number;
}

/**
 * The desktop app's title bar mark: the Hydra logo, white, or for Hydra Cloud filled
 * with five soft blobs drifting on 7-14 second loops under a faint glow. It
 * holds still while the tab is hidden and with reduced motion.
 */
export function HydraMark({ cloud = false, width = 24 }: HydraMarkProps) {
  const id = useId().replace(/:/g, "");
  const circles = useRef<(SVGCircleElement | null)[]>([]);
  const height = (width * LOGO_HEIGHT) / LOGO_WIDTH;

  useEffect(() => {
    if (!cloud) return;
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const started = performance.now();
    let frame = 0;
    let last = 0;

    const draw = (now: number) => {
      const seconds = (now - started) / 1000;
      BLOBS.forEach((blob, index) => {
        const circle = circles.current[index];
        if (!circle) return;
        const [x, y] = blobPosition(blob, seconds);
        circle.setAttribute("cx", x.toFixed(2));
        circle.setAttribute("cy", y.toFixed(2));
      });
    };

    const tick = (now: number) => {
      frame = requestAnimationFrame(tick);
      if (now - last < FRAME_MS) return;
      last = now;
      draw(now);
    };

    const sync = () => {
      cancelAnimationFrame(frame);
      if (document.hidden || reducedMotion.matches) return;
      frame = requestAnimationFrame(tick);
    };

    sync();
    document.addEventListener("visibilitychange", sync);
    reducedMotion.addEventListener("change", sync);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("visibilitychange", sync);
      reducedMotion.removeEventListener("change", sync);
    };
  }, [cloud]);

  return (
    <svg
      className={`hydra-mark${cloud ? " hydra-mark--cloud" : ""}`}
      width={width}
      height={height}
      viewBox={`0 0 ${LOGO_WIDTH} ${LOGO_HEIGHT}`}
      role="img"
      aria-label="Hydra"
    >
      {cloud ? (
        <>
          <defs>
            <mask id={`${id}-mask`}>
              {LOGO_PATHS.map((d) => (
                <path key={d} d={d} fill="white" />
              ))}
            </mask>
            {BLOBS.map((blob, index) => (
              <radialGradient key={blob.color} id={`${id}-blob-${index}`}>
                <stop
                  offset="0"
                  stopColor={blob.color}
                  stopOpacity={blob.alpha}
                />
                <stop offset="1" stopColor={blob.color} stopOpacity="0" />
              </radialGradient>
            ))}
          </defs>
          <g mask={`url(#${id}-mask)`}>
            <rect width={LOGO_WIDTH} height={LOGO_HEIGHT} fill={BASE_COLOR} />
            {BLOBS.map((blob, index) => (
              <circle
                key={blob.color}
                ref={(element) => {
                  circles.current[index] = element;
                }}
                cx={blob.center[0]}
                cy={blob.center[1]}
                r={blob.radius}
                fill={`url(#${id}-blob-${index})`}
              />
            ))}
          </g>
        </>
      ) : (
        LOGO_PATHS.map((d) => <path key={d} d={d} fill="currentColor" />)
      )}
    </svg>
  );
}

import { useCallback, useRef } from "react";
import {
  contentLeft,
  SCENE_HEIGHT,
  useScene,
  type SceneProps,
} from "./use-scene";

const SPACING = 192;
const PER_RING = 6;
const RING_GAP = 318;
const SPEED = 32;
const MIDDLE = SCENE_HEIGHT / 2;

export function ArcScene({
  isActive,
  width,
  urls,
}: Readonly<SceneProps & { urls: readonly string[] }>) {
  const boxRef = useRef<HTMLDivElement>(null);

  const draw = useCallback(
    (seconds: number) => {
      const start = contentLeft(width) + 568;
      const hub = Math.max(start + 600, width + 40);
      const firstRadius = hub - start;
      const loop = PER_RING * SPACING;
      Array.from(boxRef.current?.children ?? []).forEach((card, index) => {
        const ring = Math.floor(index / PER_RING);
        const radius = firstRadius - ring * RING_GAP;
        const speed = SPEED * Math.max(0.5, radius / firstRadius);
        const travelled =
          (index % PER_RING) * SPACING +
          ring * 104 -
          seconds * speed +
          MIDDLE +
          SPACING;
        const y = (((travelled % loop) + loop) % loop) - SPACING - MIDDLE;
        const x = hub - Math.sqrt(Math.max(0, radius * radius - y * y));
        const isShown =
          radius > 120 &&
          Math.abs(y) < Math.min(radius, 330) &&
          x < width + 160;
        const { style } = card as HTMLElement;
        style.visibility = isShown ? "" : "hidden";
        style.transform = `translate(${x}px, ${y + MIDDLE}px) translate(-50%, -50%) scale(${1 - 0.16 * (y / 300) ** 2})`;
      });
    },
    [width]
  );
  useScene(isActive, draw);

  return (
    <div ref={boxRef} className="shop-scene shop-scene--arc">
      {urls.map((url) => (
        <img
          key={url}
          className="shop-scene__tile"
          src={url}
          alt=""
          draggable={false}
        />
      ))}
    </div>
  );
}

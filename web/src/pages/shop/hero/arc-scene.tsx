import { useCallback, useMemo, useRef } from "react";
import { SceneArt } from "./scene-art";
import {
  contentLeft,
  fillScene,
  SCENE_HEIGHT,
  useScene,
  type SceneProps,
} from "./use-scene";

const SPACING = 188;
const PER_RING = 6;
const CARDS = 30;
const CARD_HEIGHT = 172;
const RING_GAP = 318;
const SPEED = 32;
const MIDDLE = SCENE_HEIGHT / 2;
const ART_LEFT = 568;
const MIN_FIRST_RADIUS = 600;
const HUB_OVERHANG = 40;
const MIN_SPEED_SHARE = 0.5;
const RING_SHIFT = 104;
const MIN_RADIUS = 120;
const MAX_CARD_OFFSET = 330;
const EDGE_ROOM = 160;
const EDGE_SHRINK = 0.16;
const SHRINK_DISTANCE = 300;

export function ArcScene({ isActive, width, items }: Readonly<SceneProps>) {
  const boxRef = useRef<HTMLDivElement>(null);
  const cards = useMemo(() => fillScene(items, CARDS, PER_RING), [items]);

  const draw = useCallback(
    (seconds: number) => {
      const start = contentLeft(width) + ART_LEFT;
      const hub = Math.max(start + MIN_FIRST_RADIUS, width + HUB_OVERHANG);
      const firstRadius = hub - start;
      const loop = PER_RING * SPACING;
      Array.from(boxRef.current?.children ?? []).forEach((card, index) => {
        const ring = Math.floor(index / PER_RING);
        const radius = firstRadius - ring * RING_GAP;
        const speed = SPEED * Math.max(MIN_SPEED_SHARE, radius / firstRadius);
        const travelled =
          (index % PER_RING) * SPACING +
          ring * RING_SHIFT -
          seconds * speed +
          MIDDLE +
          SPACING;
        const y = (((travelled % loop) + loop) % loop) - SPACING - MIDDLE;
        const x = hub - Math.sqrt(Math.max(0, radius * radius - y * y));
        const isShown =
          radius > MIN_RADIUS &&
          Math.abs(y) < Math.min(radius, MAX_CARD_OFFSET) &&
          x < width + EDGE_ROOM;
        const scale = 1 - EDGE_SHRINK * (y / SHRINK_DISTANCE) ** 2;
        const { style } = card as HTMLElement;
        style.visibility = isShown ? "" : "hidden";
        style.transform = `translate(${x}px, ${y + MIDDLE}px) translate(-50%, -50%) scale(${scale})`;
      });
    },
    [width]
  );
  useScene(isActive, draw);

  return (
    <div ref={boxRef} className="shop-scene shop-scene--arc">
      {cards.map((item, index) => (
        <span key={`${index}:${item.id}`} className="shop-scene__tile">
          <SceneArt item={item} side={CARD_HEIGHT} />
        </span>
      ))}
    </div>
  );
}

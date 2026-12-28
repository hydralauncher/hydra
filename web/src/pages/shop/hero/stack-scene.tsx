import { useCallback, useRef } from "react";
import { contentLeft, easeStep, useScene, type SceneProps } from "./use-scene";

const PERIOD_S = 2.7;
const HOLD_S = 1.4;
const MOVE_S = 1.3;
const ART_LEFT = 418;
const FRONT_TOP = 150;
const STEP = { x: 62, y: 42 };
const LEAVING_STEP = { x: 40, y: 340 };
const FRONT_LAYER = 100;
const LAYERS_PER_CARD = 4;
const SHADE_PER_CARD = 0.17;
const MAX_SHADE = 0.86;

export function StackScene({
  isActive,
  width,
  urls,
}: Readonly<SceneProps & { urls: readonly string[] }>) {
  const boxRef = useRef<HTMLDivElement>(null);

  const draw = useCallback(
    (seconds: number) => {
      const cards = boxRef.current?.children;
      if (!cards?.length) return;
      const left = contentLeft(width) + ART_LEFT;
      const turn = Math.floor(seconds / PERIOD_S);
      const moved = easeStep((seconds - turn * PERIOD_S - HOLD_S) / MOVE_S);
      const count = cards.length;
      Array.from(cards).forEach((card, index) => {
        const depth = ((((index - turn) % count) + count) % count) - moved;
        const step = depth < 0 ? LEAVING_STEP : STEP;
        const x = left + depth * step.x;
        const y = FRONT_TOP - depth * step.y;
        const { style } = card as HTMLElement;
        style.transform = `translate(${x}px, ${y}px)`;
        style.opacity = depth > count - 2 ? "0" : "1";
        style.zIndex = `${Math.round(FRONT_LAYER - depth * LAYERS_PER_CARD)}`;
        style.setProperty(
          "--shade",
          `${Math.min(MAX_SHADE, Math.max(0, depth) * SHADE_PER_CARD)}`
        );
      });
    },
    [width]
  );
  useScene(isActive, draw);

  return (
    <div ref={boxRef} className="shop-scene shop-scene--stack">
      {urls.map((url) => (
        <span key={url} className="shop-scene__card">
          <img src={url} alt="" draggable={false} />
        </span>
      ))}
    </div>
  );
}

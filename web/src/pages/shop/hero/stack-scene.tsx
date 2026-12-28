import { useCallback, useRef } from "react";
import { contentLeft, easeStep, useScene, type SceneProps } from "./use-scene";

const PERIOD_S = 2.7;
const HOLD_S = 1.4;
const MOVE_S = 1.3;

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
      const left = contentLeft(width) + 418;
      const turn = Math.floor(seconds / PERIOD_S);
      const moved = easeStep((seconds - turn * PERIOD_S - HOLD_S) / MOVE_S);
      const count = cards.length;
      Array.from(cards).forEach((card, index) => {
        const depth = ((((index - turn) % count) + count) % count) - moved;
        const isLeaving = depth < 0;
        const x = left + depth * (isLeaving ? 40 : 62);
        const y = 150 - depth * (isLeaving ? 340 : 42);
        const { style } = card as HTMLElement;
        style.transform = `translate(${x}px, ${y}px)`;
        style.opacity = depth > count - 2 ? "0" : "1";
        style.zIndex = `${Math.round(100 - depth * 4)}`;
        style.setProperty(
          "--shade",
          `${Math.min(0.86, Math.max(0, depth) * 0.17)}`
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

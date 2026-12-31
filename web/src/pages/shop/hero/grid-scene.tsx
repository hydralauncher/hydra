import { useCallback, useMemo, useRef } from "react";
import { SceneArt } from "./scene-art";
import {
  contentLeft,
  easeStep,
  fillScene,
  useScene,
  type SceneProps,
} from "./use-scene";

const PERIOD_S = 3.9;
const HOLD_S = 1.9;
const MOVE_S = 1.35;
const STAGGER_S = 0.07;
const STAGGER_STEPS = 6;
const ART_LEFT = 420;
const ART_WIDTH = 848;
const MAX_SCALE = 1.5;

const TILES: readonly (readonly [w: number, h: number])[] = [
  [332, 200],
  [332, 200],
  [332, 306],
  [160, 94],
  [160, 200],
  [332, 94],
  [332, 200],
  [332, 94],
  [332, 200],
  [160, 94],
  [332, 94],
];

const LAYOUTS: readonly (readonly (readonly [x: number, y: number])[])[] = [
  [
    [344, 44],
    [688, 256],
    [0, 44],
    [344, -62],
    [688, 44],
    [0, -62],
    [344, 256],
    [0, 362],
    [516, -168],
    [344, 574],
    [0, 574],
  ],
  [
    [688, 256],
    [0, 44],
    [344, 256],
    [688, -62],
    [688, 44],
    [0, 256],
    [344, 44],
    [344, -62],
    [0, -168],
    [344, 680],
    [0, 362],
  ],
  [
    [516, 44],
    [688, -168],
    [172, 44],
    [344, 362],
    [0, 44],
    [0, -62],
    [516, 256],
    [344, -62],
    [0, 362],
    [0, 256],
    [0, 680],
  ],
];

const CELLS = [0, 172, 344, 516, 688].flatMap((x) =>
  [-62, 44, 150, 256, 362].map((y) => [x, y] as const)
);

export function GridScene({ isActive, width, items }: Readonly<SceneProps>) {
  const tilesRef = useRef<HTMLDivElement>(null);
  const tiles = useMemo(
    () => fillScene(items, TILES.length, TILES.length),
    [items]
  );
  const left = contentLeft(width) + ART_LEFT;
  const scale = Math.min(MAX_SCALE, Math.max(1, (width - left) / ART_WIDTH));

  const draw = useCallback((seconds: number) => {
    const turn = Math.floor(seconds / PERIOD_S);
    const rest = seconds - turn * PERIOD_S - HOLD_S;
    const from = LAYOUTS[turn % LAYOUTS.length];
    const to = LAYOUTS[(turn + 1) % LAYOUTS.length];
    Array.from(tilesRef.current?.children ?? []).forEach((tile, index) => {
      const k = easeStep((rest - (index % STAGGER_STEPS) * STAGGER_S) / MOVE_S);
      const x = from[index][0] + (to[index][0] - from[index][0]) * k;
      const y = from[index][1] + (to[index][1] - from[index][1]) * k;
      (tile as HTMLElement).style.transform = `translate(${x}px, ${y}px)`;
    });
  }, []);
  useScene(isActive, draw);

  return (
    <div
      className="shop-scene shop-scene--grid"
      style={{ transform: `translateX(${left}px) scale(${scale})` }}
    >
      {CELLS.map(([x, y]) => (
        <i
          key={`${x}:${y}`}
          className="shop-scene__cell"
          style={{ left: x, top: y }}
        />
      ))}
      <div ref={tilesRef}>
        {tiles.map((item, index) => {
          const [w, h] = TILES[index];
          return (
            <span
              key={`${index}:${item.id}`}
              className="shop-scene__tile"
              style={{ width: w, height: h }}
            >
              <SceneArt item={item} side={Math.min(w, h)} />
            </span>
          );
        })}
      </div>
    </div>
  );
}

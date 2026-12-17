import cn from "classnames";
import type { WidgetType } from "../layout/layout-document";

type Block = readonly [
  kind: string,
  x: number,
  y: number,
  w: number,
  h: number,
];

const HEADER: readonly Block[] = [["t", 6, 9, 30, 6]];

const repeat = (count: number, make: (index: number) => readonly Block[]) =>
  Array.from({ length: count }, (_, index) => make(index)).flat();

const withArt = (blocks: readonly Block[]): readonly Block[] => [
  ["i", 0, 0, 100, 100],
  ...blocks,
];

const MINI: Record<WidgetType, readonly Block[]> = {
  fav: withArt([
    ["a", 6, 62, 46, 9],
    ["l", 6, 78, 32, 5],
  ]),
  now: withArt([
    ["l", 6, 30, 30, 5],
    ["a", 6, 42, 50, 9],
    ["p", 6, 62, 15, 9],
    ["p", 24, 62, 20, 9],
    ["p", 47, 62, 13, 9],
  ]),
  favgames: [
    ...HEADER,
    ...repeat(6, (index) => [["i", 6 + index * 15.4, 26, 12.6, 62]]),
  ],
  shots: [
    ["i", 0, 0, 49.4, 49],
    ["i", 50.6, 0, 49.4, 49],
    ["i", 0, 51, 49.4, 49],
    ["i", 50.6, 51, 49.4, 49],
  ],
  level: [
    ...HEADER,
    ["a", 6, 36, 22, 20],
    ["b", 6, 70, 88, 5],
    ["a", 6, 70, 56, 5],
    ["l", 6, 83, 34, 4],
  ],
  playtime: [...HEADER, ["a", 6, 42, 40, 20], ["l", 6, 74, 50, 5]],
  friends: [
    ...HEADER,
    ...repeat(4, (index) => [["c", 6 + index * 9, 30, 11, 18]]),
    ["a", 6, 60, 18, 13],
    ["l", 6, 80, 30, 5],
  ],
};

interface WidgetMiniProps {
  type: WidgetType;
  className?: string;
}

export function WidgetMini({ type, className }: Readonly<WidgetMiniProps>) {
  return (
    <span className={cn("mini", className)} aria-hidden="true">
      {MINI[type].map(([kind, x, y, w, h], index) => (
        <span
          key={index}
          className={`mb mb--${kind}`}
          style={{
            left: `${x}%`,
            top: `${y}%`,
            width: `${w}%`,
            height: `${h}%`,
          }}
        />
      ))}
    </span>
  );
}

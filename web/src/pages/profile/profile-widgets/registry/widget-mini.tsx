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

const FALLBACK: readonly Block[] = [...HEADER, ["b", 6, 24, 88, 68]];

const MINI: Partial<Record<WidgetType, readonly Block[]>> = {
  now: withArt([
    ["l", 6, 30, 30, 5],
    ["a", 6, 42, 50, 9],
    ["p", 6, 62, 15, 9],
    ["p", 24, 62, 20, 9],
    ["p", 47, 62, 13, 9],
  ]),
  favgames: withArt([
    ["a", 6, 62, 46, 9],
    ["l", 6, 78, 32, 5],
  ]),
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
  ach: [
    ...HEADER,
    ["i", 6, 30, 22, 46],
    ["a", 32, 34, 30, 9],
    ["l", 32, 50, 22, 5],
    ["p", 32, 62, 18, 7],
  ],
  badges: [
    ...HEADER,
    ...repeat(4, (index) => [["a", 6 + index * 23, 34, 18, 34]]),
  ],
  activity: [
    ...HEADER,
    ...repeat(5, (row) =>
      repeat(14, (col) => [
        [
          (row * 7 + col * 5) % 4 === 0 || (row + col) % 5 === 0 ? "a" : "b",
          6 + col * 6.3,
          26 + row * 13.5,
          5,
          10,
        ],
      ])
    ),
  ],
  friends: [
    ...HEADER,
    ...repeat(4, (index) => [["c", 6 + index * 9, 30, 11, 18]]),
    ["a", 6, 60, 18, 13],
    ["l", 6, 80, 30, 5],
  ],
  plat: [
    ...HEADER,
    ...repeat(5, (index) => [
      ["b", 6 + index * 18, 26, 16, 50],
      ["a", 7 + index * 18, 68, 7, 6],
    ]),
  ],
  rev: [
    ...HEADER,
    ["b", 6, 24, 12, 30],
    ["a", 22, 27, 30, 7],
    ["l", 22, 39, 20, 5],
    ["l", 6, 64, 88, 4],
    ["l", 6, 74, 80, 4],
    ["l", 6, 84, 56, 4],
  ],
  genres: [
    ...HEADER,
    ...repeat(3, (index) => [
      ["l", 6, 27 + index * 22, 30, 5],
      ["l", 82, 27 + index * 22, 12, 5],
      ["b", 6, 36 + index * 22, 88, 4],
      ["a", 6, 36 + index * 22, [62, 40, 28][index], 4],
    ]),
  ],
  note: [
    ...HEADER,
    ["l", 6, 30, 82, 6],
    ["l", 6, 44, 76, 6],
    ["l", 6, 58, 84, 6],
    ["l", 6, 72, 48, 6],
  ],
  coll: [
    ["b", 14, 22, 30, 52],
    ["b", 56, 22, 30, 52],
    ["i", 34, 16, 32, 58],
    ["a", 28, 80, 44, 6],
  ],
};

interface WidgetMiniProps {
  type: WidgetType;
  className?: string;
}

export function WidgetMini({ type, className }: Readonly<WidgetMiniProps>) {
  return (
    <span className={cn("mini", className)} aria-hidden="true">
      {(MINI[type] ?? FALLBACK).map(([kind, x, y, w, h], index) => (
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

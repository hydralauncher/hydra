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
  music: [
    ["c", 6, 14, 42, 72],
    ["a", 56, 32, 32, 8],
    ["l", 56, 47, 22, 5],
    ["l", 56, 66, 36, 4],
  ],
  case: [
    ["b", 33, 10, 34, 58],
    ["a", 26, 76, 48, 6],
    ["l", 34, 87, 32, 4],
  ],
  coll: [
    ["b", 14, 22, 30, 52],
    ["b", 56, 22, 30, 52],
    ["i", 34, 16, 32, 58],
    ["a", 28, 80, 44, 6],
  ],
  g_bal_best: [
    ["a", 22, 8, 56, 11],
    ["b", 8, 25, 84, 20],
    ...repeat(3, (index) => [["b", 8 + index * 29, 51, 26, 20]]),
    ["l", 8, 80, 50, 5],
    ["p", 74, 79, 18, 7],
  ],
  g_bal_jk1: [
    ["a", 20, 8, 60, 11],
    ["i", 8, 26, 26, 64],
    ["l", 40, 28, 36, 6],
    ["p", 40, 40, 16, 7],
    ...repeat(3, (index) => [["b", 40, 52 + index * 13, 52, 10]]),
  ],
  g_bal_jk5: [
    ["a", 20, 8, 60, 11],
    ["l", 34, 24, 32, 4],
    ...repeat(5, (index) => [["i", 10 + index * 16.5, 36, 14, 40]]),
    ["l", 34, 84, 32, 5],
  ],
  g_bal_hands: [
    ["a", 20, 8, 60, 11],
    ...repeat(6, (index) => [
      ["b", 8, 25 + index * 12, 84, 10],
      ["p", 10, 27 + index * 12, 10, 6],
      ["l", 24, 28 + index * 12, 34, 4],
    ]),
  ],
  g_bal_decks: [
    ["a", 20, 8, 60, 11],
    ...repeat(5, (index) => [["i", 8 + index * 17.5, 26, 14, 34]]),
    ["b", 8, 66, 84, 24],
  ],
  g_bal_col: [
    ["a", 20, 8, 60, 11],
    ["l", 30, 24, 40, 5],
    ...repeat(5, (index) => [
      ["b", 8, 34 + index * 12, 84, 9],
      ["a", 8, 34 + index * 12, [60, 44, 72, 30, 52][index], 9],
    ]),
  ],
  g_bal_sum: [
    ["a", 20, 8, 60, 11],
    ["l", 30, 23, 40, 4],
    ["b", 8, 32, 34, 58],
    ...repeat(5, (index) => [["b", 46, 32 + index * 12, 46, 9]]),
  ],
  g_bal_shop: [
    ["i", 20, 6, 60, 22],
    ...repeat(2, (col) =>
      repeat(4, (row) => [["b", 8 + col * 43, 34 + row * 15, 41, 12]])
    ),
  ],
  g_bal_cons: [
    ["a", 20, 8, 60, 11],
    ...repeat(3, (index) => [["i", 14 + index * 26, 26, 20, 48]]),
    ["l", 30, 82, 40, 5],
  ],
  g_bal_stakes: [
    ["a", 20, 8, 60, 11],
    ...repeat(8, (index) => [["c", 7 + index * 11, 28, 9, 14]]),
    ["b", 8, 50, 84, 22],
    ["b", 8, 78, 84, 5],
    ["a", 8, 78, 30, 5],
  ],
  g_hades_save_slot: [
    ["b", 6, 12, 88, 76],
    ...repeat(4, (index) => [
      ["l", 14, 22 + index * 16, 26, 4],
      ["p", 56, 22 + index * 16, 28, 5],
    ]),
  ],
  g_hades_last_escape: [
    ["a", 8, 10, 30, 8],
    ["i", 8, 26, 26, 26],
    ["l", 8, 60, 30, 4],
    ["l", 8, 72, 24, 4],
    ...repeat(8, (index) => [
      ["c", 46 + (index % 4) * 12, 26 + Math.floor(index / 4) * 16, 10, 10],
    ]),
  ],
  g_hades_deaths: [
    ["b", 6, 10, 88, 22],
    ["a", 36, 40, 28, 12],
    ["i", 28, 62, 44, 28],
  ],
  g_hades_keepsakes: [
    ...repeat(2, (row) =>
      repeat(5, (col) => [["c", 10 + col * 11, 14 + row * 18, 9, 12]])
    ),
    ...repeat(4, (index) => [["c", 10 + index * 14, 56, 11, 14]]),
    ["b", 68, 14, 24, 56],
  ],
  g_hades_mirror: [
    ["l", 30, 8, 40, 6],
    ...repeat(3, (row) =>
      repeat(3, (col) => [["c", 22 + col * 20, 24 + row * 22, 14, 14]])
    ),
  ],
  g_hades_bonds: [
    ["b", 6, 10, 88, 8],
    ["i", 8, 24, 20, 50],
    ...repeat(4, (row) =>
      repeat(4, (col) => [["c", 36 + col * 14, 26 + row * 14, 10, 10]])
    ),
  ],
  g_hades_arms: [
    ...repeat(6, (index) => [
      ["i", 6 + index * 15, 14, 12, 50],
      ["l", 6 + index * 15, 72, 12, 4],
    ]),
  ],
  g_hades_records: [
    ["a", 8, 8, 40, 8],
    ...repeat(6, (index) => [
      ["c", 8, 24 + index * 11, 7, 7],
      ["l", 20, 25 + index * 11, 24, 4],
      ["p", 60, 25 + index * 11, 30, 4],
    ]),
  ],
  g_hades_resources: [
    ...repeat(4, (index) => [
      ["c", 10 + index * 22, 30, 14, 14],
      ["l", 10 + index * 22, 56, 16, 5],
    ]),
  ],
  g_hades_prophecies: [
    ["a", 20, 6, 60, 8],
    ["b", 10, 20, 80, 4],
    ...repeat(7, (index) => [
      ["c", 10, 32 + index * 9, 6, 6],
      ["l", 22, 33 + index * 9, 56, 4],
    ]),
  ],
  g_hades_escapes: [
    ["c", 14, 24, 14, 14],
    ["a", 32, 24, 42, 14],
    ["l", 30, 54, 40, 5],
    ["l", 36, 68, 28, 4],
  ],
  g_hades_fishing: [
    ["a", 8, 8, 44, 8],
    ...repeat(3, (row) =>
      repeat(6, (col) => [["c", 8 + col * 14, 26 + row * 22, 10, 10]])
    ),
  ],
  g_hades_favorite_god: [
    ["i", 6, 10, 40, 80],
    ["l", 54, 18, 36, 4],
    ["a", 54, 30, 36, 10],
    ["c", 62, 50, 20, 20],
    ["l", 56, 80, 32, 4],
  ],
  g_hades_god_speaks: [
    ["i", 6, 8, 36, 84],
    ["b", 46, 46, 48, 44],
    ["l", 52, 56, 36, 4],
    ["l", 52, 68, 28, 4],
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

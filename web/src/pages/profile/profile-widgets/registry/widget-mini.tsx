import cn from "classnames";
import type { WidgetType } from "../layout/layout-document";
import { PreviewImage } from "./preview-image";
import { useWidgetPreviewUrl } from "./widget-previews";
import { WIDGET_REGISTRY } from "./widget-registry";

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
  g_cup_slots: [
    ["a", 22, 8, 56, 10],
    ...repeat(3, (index) => [
      ["b", 10, 24 + index * 23, 80, 19],
      ["i", 13, 27 + index * 23, 12, 13],
      ["l", 30, 29 + index * 23, 34, 5],
      ["p", 72, 29 + index * 23, 14, 6],
    ]),
  ],
  g_cup_equip: [
    ["b", 8, 8, 84, 84],
    ["a", 26, 14, 48, 9],
    ...repeat(4, (index) => [["i", 13 + index * 19, 32, 16, 20]]),
    ["l", 14, 62, 72, 5],
    ["l", 14, 72, 52, 4],
    ["l", 14, 80, 60, 4],
  ],
  g_cup_list: [
    ["b", 8, 8, 84, 84],
    ["a", 22, 13, 56, 8],
    ...repeat(6, (index) => [
      ["c", 14, 28 + index * 10, 6, 6],
      ["l", 24, 29 + index * 10, 40, 4],
      ["p", 72, 28 + index * 10, 12, 6],
    ]),
  ],
  g_cup_deaths: [
    ["b", 8, 8, 84, 84],
    ["a", 24, 14, 52, 9],
    ["l", 14, 36, 72, 3],
    ...repeat(5, (index) => [["c", 16 + index * 16, 33, 6, 9]]),
    ["i", 34, 52, 32, 30],
  ],
  g_cup_coins: [
    ["a", 22, 8, 56, 10],
    ["c", 14, 26, 20, 20],
    ["l", 40, 30, 44, 8],
    ...repeat(5, (index) => [["b", 12 + index * 16, 56, 12, 30]]),
  ],
  g_cup_ach: [
    ["b", 8, 8, 84, 84],
    ["a", 14, 14, 72, 12],
    ["l", 14, 32, 72, 4],
    ...repeat(4, (row) =>
      repeat(5, (col) => [["c", 15 + col * 15, 41 + row * 12, 9, 8]])
    ),
  ],
  g_cup_results: [
    ["a", 18, 8, 64, 12],
    ["i", 8, 28, 34, 60],
    ...repeat(4, (index) => [["l", 48, 32 + index * 10, 40, 5]]),
    ["c", 56, 74, 20, 16],
  ],
  g_hk_slots: [
    ...repeat(4, (index) => [
      ["b", 8, 10 + index * 21, 84, 17],
      ["c", 12, 13 + index * 21, 10, 10],
      ["l", 26, 14 + index * 21, 30, 4],
      ["p", 72, 14 + index * 21, 16, 6],
    ]),
  ],
  g_hk_charms: [
    ["a", 30, 8, 40, 8],
    ...repeat(5, (index) => [["c", 12 + index * 16, 22, 11, 11]]),
    ["l", 12, 38, 60, 3],
    ...repeat(10, (index) => [
      ["i", 12 + (index % 5) * 16, 46 + Math.floor(index / 5) * 18, 11, 11],
    ]),
  ],
  g_hk_journal: [
    ["a", 30, 8, 40, 8],
    ...repeat(6, (index) => [
      ["i", 10, 22 + index * 11, 8, 8],
      ["l", 22, 24 + index * 11, 24, 4],
    ]),
    ["b", 54, 22, 36, 40],
    ["l", 54, 68, 36, 4],
    ["l", 54, 76, 28, 4],
  ],
  g_hk_map: [
    ["a", 30, 8, 40, 8],
    ["b", 36, 22, 24, 12],
    ["b", 10, 36, 30, 18],
    ["b", 42, 36, 26, 24],
    ["b", 70, 44, 20, 28],
    ["b", 14, 58, 26, 20],
    ["l", 34, 86, 32, 4],
  ],
  g_hk_pantheons: [
    ["a", 30, 8, 40, 8],
    ...repeat(5, (index) => [
      ["b", 8 + index * 17, 24, 14, 44],
      ["p", 9 + index * 17, 72, 12, 4],
    ]),
    ["l", 26, 84, 48, 4],
  ],
  g_hk_achievements: [
    ["a", 30, 8, 40, 8],
    ...repeat(4, (index) => [
      ["i", 12, 24 + index * 18, 11, 12],
      ["l", 28, 26 + index * 18, 34, 4],
      ["l", 28, 33 + index * 18, 52, 3],
    ]),
  ],
  g_hk_achievement_icons: [
    ["a", 30, 8, 40, 8],
    ...repeat(21, (index) => [
      ["c", 10 + (index % 7) * 12, 28 + Math.floor(index / 7) * 18, 8, 12],
    ]),
    ["l", 38, 86, 24, 4],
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
  const game = WIDGET_REGISTRY.find((spec) => spec.id === type)?.statsGame;
  const picture = useWidgetPreviewUrl(type, game);
  const blocks = (MINI[type] ?? FALLBACK).map(([kind, x, y, w, h], index) => (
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
  ));

  return (
    <span className={cn("mini", className)} aria-hidden="true">
      {picture ? (
        <PreviewImage src={picture} className="mini__shot" fallback={blocks} />
      ) : (
        blocks
      )}
    </span>
  );
}

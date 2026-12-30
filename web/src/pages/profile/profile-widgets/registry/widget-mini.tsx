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
  g_dave_log: [
    ["b", 10, 8, 80, 84],
    ["a", 36, 16, 28, 16],
    ...repeat(4, (index) => [
      ["l", 16, 43 + index * 12, 24, 4],
      ["t", 66, 42 + index * 12, 18, 6],
    ]),
  ],
  g_dave_depth: withArt([
    ["c", 44, 38, 12, 19],
    ["a", 32, 68, 36, 13],
    ["l", 36, 86, 28, 4],
  ]),
  g_dave_longest: [
    ["c", 35, 8, 30, 48],
    ["a", 32, 64, 36, 13],
    ["l", 36, 83, 28, 4],
  ],
  g_dave_haul: [
    ["a", 6, 9, 18, 18],
    ["t", 28, 14, 36, 7],
    ...repeat(3, (row) =>
      repeat(6, (col) => [["i", 6 + col * 15, 38 + row * 19, 11, 12]])
    ),
  ],
  g_dave_kills: [
    ["a", 6, 34, 26, 18],
    ["l", 6, 58, 20, 5],
    ...repeat(4, (index) => [
      ["i", 38, 12 + index * 20, 14, 14],
      ["b", 56, 17 + index * 20, 36 - index * 8, 6],
    ]),
  ],
  g_dave_bosses: [
    ["a", 6, 36, 20, 16],
    ["l", 6, 58, 20, 5],
    ...repeat(6, (index) => [["i", 32 + index * 10.4, 24, 9, 52]]),
  ],
  g_dave_alive: [
    ["i", 14, 24, 24, 52],
    ["a", 46, 32, 38, 14],
    ["a", 46, 50, 38, 14],
  ],
  g_dave_stars: [
    ["a", 8, 24, 22, 22],
    ["l", 6, 58, 26, 5],
    ...repeat(2, (row) =>
      repeat(4, (col) => [["i", 38 + col * 14.5, 12 + row * 40, 12.5, 36]])
    ),
  ],
  g_dave_fish: [
    ["a", 6, 8, 24, 16],
    ["t", 34, 13, 32, 6],
    ...repeat(5, (index) => [["b", 6, 32 + index * 12.5, 88, 9]]),
  ],
  g_dave_kaiju: [
    ["a", 6, 36, 22, 16],
    ["l", 6, 58, 20, 5],
    ...repeat(2, (row) =>
      repeat(6, (col) => [["i", 34 + col * 10.2, 24 + row * 28, 9, 24]])
    ),
  ],
  g_dave_profit: [
    ["t", 32, 9, 36, 6],
    ["a", 24, 21, 52, 18],
    ["b", 6, 50, 88, 8],
    ["b", 6, 64, 30, 8],
    ["b", 6, 78, 88, 14],
  ],
  g_dave_night: [
    ["t", 6, 18, 30, 7],
    ["a", 6, 36, 46, 22],
    ["l", 6, 70, 36, 5],
    ["i", 66, 22, 26, 78],
  ],
  g_dave_rank: [
    ["c", 14, 24, 32, 50],
    ["a", 54, 32, 36, 13],
    ["l", 60, 54, 24, 5],
  ],
  g_dave_staff: [
    ["a", 6, 8, 10, 14],
    ["t", 20, 12, 36, 6],
    ...repeat(3, (row) =>
      repeat(5, (col) => [["i", 6 + col * 18, 29 + row * 22, 16, 20]])
    ),
  ],
  g_dave_dishes: [
    ["a", 6, 32, 18, 22],
    ["l", 6, 62, 20, 5],
    ...repeat(4, (index) => [["i", 32 + index * 16, 22, 14, 56]]),
  ],
  g_dave_taste: [
    ["i", 10, 28, 34, 34],
    ["a", 54, 28, 34, 20],
    ["l", 26, 76, 48, 5],
  ],
  g_dave_arcade: repeat(4, (index) => [
    ["i", 0, index * 25, 100, 24],
    ["t", 6, 5 + index * 25, 26, 9],
  ]),
  g_re7_arsenal: [
    ...repeat(3, (row) =>
      repeat(3, (col) => [["i", 6 + col * 31, 8 + row * 19, 27, 13]])
    ),
    ["a", 6, 68, 18, 20],
    ["i", 44, 72, 20, 10],
    ["i", 70, 72, 20, 10],
  ],
  g_re7_everywhere: [
    ["a", 8, 10, 22, 40],
    ["t", 8, 60, 34, 6],
    ["l", 8, 71, 26, 4],
    ["i", 58, 12, 32, 80],
  ],
  g_re7_clock: [
    ["a", 18, 6, 64, 10],
    ["l", 26, 19, 48, 3],
    ["i", 30, 28, 40, 58],
    ["l", 20, 91, 60, 3],
  ],
  g_re7_coins: [
    ["i", 5, 12, 30, 74],
    ["a", 46, 10, 42, 24],
    ...repeat(3, (row) =>
      repeat(6, (col) => [["c", 41 + col * 9.4, 50 + row * 15, 7.5, 12]])
    ),
  ],
  g_re7_files: [
    ["a", 4, 20, 14, 40],
    ["l", 4, 68, 14, 6],
    ...repeat(2, (row) =>
      repeat(8, (col) => [["i", 24 + col * 9.4, 8 + row * 45, 8.4, 39]])
    ),
  ],
  g_re7_knife: [
    ["a", 4, 20, 14, 44],
    ["l", 4, 74, 18, 10],
    ...repeat(8, (index) => [["b", 28 + index * 3, 26, 1, 40]]),
    ["i", 56, 36, 40, 26],
  ],
  g_re7_guards: withArt([
    ["a", 6, 16, 26, 48],
    ["l", 6, 74, 40, 10],
  ]),
  g_re7_healing: withArt([
    ["a", 24, 6, 52, 18],
    ["l", 24, 28, 52, 4],
    ["l", 28, 34, 44, 4],
  ]),
  g_re7_itembox: [
    ["a", 26, 6, 48, 26],
    ["l", 16, 37, 68, 5],
    ["i", 12, 50, 76, 34],
    ["l", 20, 90, 60, 4],
  ],
  g_re7_survival: [
    ["i", 42, 8, 52, 84],
    ["a", 48, 34, 28, 22],
    ["l", 5, 30, 32, 7],
    ["l", 5, 42, 28, 7],
    ["l", 5, 58, 30, 4],
  ],
  g_re7_restarts: withArt([
    ["a", 68, 14, 22, 48],
    ["l", 66, 72, 26, 6],
    ["l", 63, 82, 32, 6],
  ]),
  g_re7_twentyone: [
    ["a", 6, 18, 28, 42],
    ["l", 6, 68, 24, 8],
    ["i", 42, 10, 24, 72],
    ["i", 70, 14, 24, 72],
  ],
  g_re7_wins: [
    ["i", 4, 8, 32, 86],
    ["a", 50, 14, 38, 46],
    ["l", 46, 70, 46, 9],
  ],
  g_re7_nightmare: withArt([
    ["a", 10, 64, 80, 12],
    ["l", 24, 79, 52, 4],
    ["l", 28, 85, 44, 4],
  ]),
  g_re7_birthday: [
    ["a", 5, 8, 42, 20],
    ["l", 5, 33, 38, 4],
    ...repeat(4, (index) => [
      ["b", 5, 58 + index * 10, 26 + index * 4, 5],
      ["b", 54, 58 + index * 10, 24 + index * 4, 5],
    ]),
  ],
  g_nine_sols_record: [
    ["i", 24, 4, 52, 54],
    ["a", 8, 62, 44, 12],
    ...repeat(3, (index) => [["b", 8 + index * 29, 80, 26, 14]]),
  ],
  g_nine_sols_bosses: [
    ["a", 4, 34, 18, 18],
    ["l", 5, 60, 16, 5],
    ...repeat(8, (index) => [["i", 26 + index * 9, 10, 8, 80]]),
  ],
  g_nine_sols_deaths: [
    ["a", 6, 22, 46, 34],
    ["t", 6, 64, 30, 9],
    ["i", 60, 12, 34, 82],
  ],
  g_nine_sols_pace: [
    ["a", 6, 24, 44, 26],
    ["t", 6, 60, 36, 8],
    ["i", 66, 14, 26, 78],
  ],
  g_nine_sols_hours: withArt([
    ["a", 6, 10, 66, 28],
    ["t", 6, 82, 44, 9],
  ]),
  g_nine_sols_level: [
    ["c", 22, 14, 56, 42],
    ["a", 32, 40, 36, 20],
    ["b", 10, 72, 80, 6],
    ["l", 24, 84, 52, 5],
  ],
  g_nine_sols_jades: [
    ["a", 5, 34, 20, 20],
    ["l", 6, 60, 18, 5],
    ...repeat(4, (row) =>
      repeat(7, (col) => [["i", 31 + col * 9.4, 7 + row * 22, 7.6, 18]])
    ),
  ],
  g_nine_sols_loadout: [
    ["a", 5, 30, 20, 22],
    ["l", 6, 62, 18, 6],
    ...repeat(5, (index) => [["i", 30 + index * 13.4, 12, 12, 76]]),
  ],
  g_nine_sols_skills: [
    ["a", 7, 30, 22, 24],
    ["l", 6, 62, 24, 6],
    ...repeat(6, (row) =>
      repeat(6, (col) => [["i", 38 + col * 9.8, 6 + row * 15, 8, 13]])
    ),
  ],
  g_nine_sols_arrows: [
    ["i", 26, 4, 48, 24],
    ["a", 28, 31, 44, 11],
    ...repeat(3, (index) => [
      ["i", 6, 50 + index * 16, 22, 13],
      ["b", 34, 54 + index * 16, 58, 5],
    ]),
  ],
  g_nine_sols_heals: [
    ["a", 5, 24, 16, 50],
    ["t", 25, 20, 40, 14],
    ...repeat(8, (index) => [["i", 25 + index * 5.4, 44, 4.4, 14]]),
    ["i", 72, 10, 24, 80],
  ],
  g_nine_sols_qi: [
    ["a", 8, 22, 36, 32],
    ...repeat(5, (index) => [["i", 50 + index * 8.4, 16, 7, 46]]),
    ["t", 14, 74, 72, 13],
  ],
  g_nine_sols_nodes: [
    ["a", 6, 34, 32, 22],
    ["l", 6, 62, 30, 5],
    ...repeat(8, (index) => [
      ["l", 46, 9 + index * 11, 24, 4],
      ["b", 74, 9 + index * 11, 20 - (index % 3) * 5, 4],
    ]),
  ],
  g_nine_sols_database: [
    ["a", 4, 28, 16, 26],
    ["l", 4, 64, 16, 8],
    ...repeat(8, (index) => [["i", 24 + index * 9.4, 10, 8.4, 80]]),
  ],
  g_persona_5_royal_card: withArt([
    ["a", 6, 18, 34, 14],
    ["t", 6, 40, 24, 6],
    ["t", 6, 72, 20, 16],
    ["l", 40, 34, 22, 8],
    ["l", 38, 50, 26, 8],
  ]),
  g_persona_5_royal_date: withArt([
    ["a", 8, 12, 48, 30],
    ["i", 64, 12, 20, 20],
    ["t", 8, 48, 56, 12],
    ["b", 38, 74, 56, 14],
  ]),
  g_persona_5_royal_playtime: [
    ["i", 58, 10, 32, 60],
    ["a", 8, 34, 40, 12],
    ["t", 8, 60, 46, 16],
    ["l", 8, 84, 34, 5],
  ],
  g_persona_5_royal_social: [
    ["c", 8, 14, 30, 72],
    ...repeat(5, (index) => [
      ["t", 48, 12 + index * 16, 18, 9],
      ["b", 70, 13 + index * 16, 24, 7],
    ]),
  ],
  g_persona_5_royal_confidants: [
    ["a", 5, 6, 28, 10],
    ...repeat(3, (row) =>
      repeat(8, (index) => [["i", 5 + index * 11.4, 22 + row * 23, 9.6, 20]])
    ),
    ["l", 5, 93, 24, 4],
  ],
  g_persona_5_royal_thieves: repeat(8, (index) => [
    ["i", 8, 8 + index * 11, 20, 9],
    ["b", 30, 9 + index * 11, 62, 7],
  ]),
  g_persona_5_royal_persona: [
    ["i", 5, 14, 26, 64],
    ["t", 5, 82, 24, 9],
    ...repeat(5, (index) => [["b", 36, 14 + index * 15, 24, 8]]),
    ...repeat(5, (index) => [["l", 66, 14 + index * 15, 28, 8]]),
  ],
  g_persona_5_royal_calendar: [
    ["a", 6, 6, 38, 12],
    ...repeat(5, (row) =>
      repeat(7, (index) => [
        ["i", 6 + index * 12.8, 26 + row * 13.4, 10.8, 10.4],
      ])
    ),
  ],
  g_persona_5_royal_velvet: withArt([
    ["t", 8, 10, 60, 12],
    ["a", 8, 36, 40, 26],
    ["b", 0, 80, 100, 11],
  ]),
  g_persona_5_royal_calling: [
    ["a", 6, 18, 40, 54],
    ["t", 54, 16, 36, 10],
    ["l", 54, 36, 40, 5],
    ["l", 54, 46, 38, 5],
    ["l", 54, 56, 30, 5],
    ["l", 68, 82, 26, 4],
  ],
  g_persona_5_royal_run: [
    ["t", 8, 10, 44, 8],
    ["i", 8, 26, 66, 18],
    ["a", 8, 52, 30, 20],
    ["l", 8, 82, 44, 7],
  ],
  g_persona_5_royal_items: repeat(6, (index) => [
    ["i", 8, 10 + index * 14, 18, 8],
    ["l", 32, 11 + index * 14, 36, 6],
    ["t", 78, 10 + index * 14, 14, 8],
  ]),
  g_persona_5_royal_journey: [
    ["t", 5, 8, 24, 10],
    ["b", 5, 58, 90, 5],
    ...repeat(5, (index) => [["i", 9 + index * 14, 28, 9, 28]]),
    ["a", 78, 20, 17, 62],
  ],
  g_persona_5_royal_saves: [
    ["t", 12, 8, 26, 14],
    ["a", 24, 24, 72, 28],
    ...repeat(4, (index) => [["b", 34 + index * 4, 56 + index * 10, 60, 7]]),
  ],
  g_persona_5_royal_awards: [
    ["a", 6, 6, 42, 10],
    ...repeat(7, (index) => [["l", 9 + index, 24 + index * 8, 30, 4]]),
    ["i", 66, 14, 18, 32],
    ["b", 58, 62, 38, 26],
  ],
  g_re4_story: withArt([
    ["t", 6, 14, 34, 8],
    ...repeat(3, (index) => [
      ["l", 6 + index * 32, 68, 22, 5],
      ["a", 6 + index * 32, 77, 18, 13],
    ]),
  ]),
  g_re4_merc: withArt([
    ["t", 56, 8, 38, 7],
    ["l", 62, 56, 32, 6],
    ["a", 50, 66, 44, 15],
    ...repeat(5, (index) => [["c", 58 + index * 7.4, 85, 6, 9]]),
  ]),
  g_re4_case: [
    ["b", 6, 14, 88, 74],
    ["i", 12, 22, 34, 18],
    ["i", 50, 22, 14, 36],
    ["i", 68, 22, 20, 16],
    ["i", 12, 46, 24, 32],
    ["i", 42, 64, 46, 14],
  ],
  g_re4_caps: [
    ["t", 6, 8, 34, 7],
    ...repeat(4, (row) =>
      repeat(6, (col) => [["c", 8 + col * 14.5, 24 + row * 18, 9, 14]])
    ),
  ],
  g_re4_type: [
    ["t", 6, 8, 40, 7],
    ...repeat(5, (row) => [[row === 2 ? "a" : "b", 10, 22 + row * 14, 80, 10]]),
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
  g_hades2_save_slot: [
    ["b", 6, 12, 88, 76],
    ["a", 12, 22, 34, 10],
    ...repeat(3, (index) => [
      ["l", 14 + index * 28, 48, 20, 4],
      ["p", 14 + index * 28, 58, 22, 6],
    ]),
  ],
  g_hades2_arcana: [
    ["a", 22, 8, 56, 10],
    ...repeat(5, (index) => [
      ["c", 8 + index * 17, 34 + Math.abs(2 - index) * 4, 13, 24],
    ]),
    ["b", 36, 66, 28, 20],
  ],
  g_hades2_grasp: [
    ["i", 14, 6, 72, 88],
    ["a", 38, 14, 24, 14],
    ["l", 34, 32, 32, 4],
  ],
  g_hades2_insight: [
    ["i", 0, 0, 100, 100],
    ["l", 8, 34, 36, 5],
    ["a", 8, 46, 30, 16],
    ["l", 8, 70, 40, 4],
  ],
  g_hades2_last_night: [
    ["i", 0, 0, 100, 100],
    ["b", 10, 44, 80, 12],
    ...repeat(8, (index) => [
      ["c", 10 + (index % 4) * 21, 64 + Math.floor(index / 4) * 16, 16, 12],
    ]),
  ],
  g_hades2_routes: [
    ["i", 0, 0, 49, 100],
    ["i", 51, 0, 49, 100],
    ["a", 10, 40, 28, 12],
    ["a", 60, 40, 28, 12],
    ["b", 8, 70, 34, 8],
    ["b", 58, 70, 34, 8],
  ],
  g_hades2_fav_weapon: [
    ["i", 0, 0, 100, 100],
    ["i", 30, 8, 40, 36],
    ["b", 14, 52, 72, 38],
    ...repeat(4, (index) => [["c", 22 + index * 14, 92, 10, 6]]),
  ],
  g_hades2_keepsakes: [
    ...repeat(3, (row) =>
      repeat(6, (col) => [["c", 8 + col * 14, 14 + row * 24, 10, 16]])
    ),
    ["l", 30, 88, 40, 4],
  ],
  g_hades2_familiars: [
    ["a", 8, 8, 40, 8],
    ...repeat(5, (index) => [
      ["c", 6 + index * 18, 28, 14, 30],
      ["l", 6 + index * 18, 66, 14, 4],
    ]),
  ],
  g_hades2_fav_familiar: [
    ["i", 0, 0, 100, 100],
    ["i", 18, 24, 64, 40],
    ["b", 26, 76, 48, 10],
  ],
  g_hades2_favorite_god: [
    ["i", 0, 0, 100, 100],
    ["l", 58, 18, 34, 4],
    ["a", 58, 30, 34, 10],
    ["c", 66, 52, 18, 18],
  ],
  g_hades2_gathering: [
    ...repeat(6, (index) => [
      ["c", 8 + index * 14.5, 28, 10, 22],
      ["l", 8 + index * 14.5, 60, 10, 5],
    ]),
  ],
  g_hades2_records: [
    ["i", 0, 0, 100, 100],
    ...repeat(4, (index) => [
      ["l", 10, 24 + index * 14, 28, 4],
      ["p", 52, 24 + index * 14, 28, 4],
    ]),
  ],
  g_hades2_rank: [
    ["i", 0, 0, 100, 100],
    ["i", 14, 16, 30, 56],
    ["a", 52, 36, 36, 12],
    ["l", 52, 56, 28, 4],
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

export const BMW_WIDGET_TYPES = [
  "g_bmw_equip",
  "g_bmw_spells",
  "g_bmw_spirits",
  "g_bmw_diary",
  "g_bmw_talents",
  "g_bmw_relics",
  "g_bmw_save",
  "g_bmw_shrine",
  "g_bmw_journey",
  "g_bmw_ach",
  "g_bmw_med",
] as const;

export type BmwWidgetType = (typeof BMW_WIDGET_TYPES)[number];

export const isBmwType = (type: string): type is BmwWidgetType =>
  (BMW_WIDGET_TYPES as readonly string[]).includes(type);

export interface BmwSlot {
  slot: number;
  hasStats: boolean;
  level: number | null;
  playtimeSeconds: number | null;
  savedAt: number | null;
}

export type Pair = readonly [en: string, local: string];

export interface Item {
  k: string;
  n: Pair;
  t: number;
  i?: number;
  s?: number;
  a?: [number, number][];
  fx?: Pair;
  br?: Pair;
  sk?: Pair;
  q?: number;
  pas?: Pair;
}

export interface TreeColumn {
  id: number;
  n?: Pair;
  nodes: [number, number, number][];
  lines: [number, number, string][];
}

export interface Tree {
  n: Pair;
  d: Pair;
  cols: TreeColumn[];
}

export interface BmwTables {
  items: Record<string, Item>;
  w: Record<string, Pair>;
  suits: Record<string, { n: Pair; fx: [number, Pair][] }>;
  tal: Record<string, { n: Pair; d?: (Pair | null)[]; m?: number }>;
  trees: Tree[];
  relics: Record<
    string,
    { n: Pair; ty: Pair; nodes: number[]; pas: number; br: Pair | null }
  >;
  chap: Record<string, { p: Pair; n: Pair }>;
  shr: Record<string, { n: Pair; c: number }>;
  med: Record<string, { n: Pair; c: number }>;
  ach: [number, Pair, Pair, number][];
  seen: number[];
  twin: Record<string, number>;
  medo: number[];
  spo: number[];
  tx: {
    t: Record<string, [number, number, number[], number[], number]>;
    s: Record<string, [number, number]>;
    cd: Record<string, Pair>;
    w: Record<string, Pair>;
  };
  hub: {
    side: [Pair, Pair][];
    sp: Pair;
    no: [Pair, Pair];
    type: [Pair, Pair][];
  };
  off: Record<string, number>;
}

export interface JournalCard {
  n: Pair;
  p: Pair;
  c: string;
  r?: number;
  s: Pair[];
}

export interface BmwJournal {
  cards: Record<string, JournalCard>;
  ch: Record<string, number>;
  ring: Record<string, [number, number, number, number]>;
  pc: number[];
  q: number[][];
  whole: number[];
  log: Record<string, string>;
}

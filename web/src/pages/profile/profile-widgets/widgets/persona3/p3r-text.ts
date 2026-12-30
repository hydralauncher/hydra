import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

export type Pair = readonly [en: string, pt: string];
export type SpriteRect = readonly [
  atlas: number,
  x: number,
  y: number,
  w: number,
  h: number,
];
export type Box = readonly [x: number, y: number, w: number, h: number];
export type Word = readonly [w: number, h: number, path: string];
export type EventRow = readonly [
  month: number,
  day: number,
  endMonth: number,
  endDay: number,
  en: string,
  pt: string,
];

export interface RequestInfo {
  t: Pair;
  k: Pair;
  h: Pair;
  r: number | readonly [count: number, item: Pair];
  d: number;
  e: 0 | readonly [month: number, day: number];
}

export interface Area {
  0: number;
  1: number;
  2: Pair;
}

export interface P3RText {
  sprites: Record<string, SpriteRect>;
  spritesPt: Record<string, SpriteRect>;
  names: Record<string, string>;
  places: Record<string, string>;
  arcana: string[];
  personas: {
    videos: Record<string, string>;
    affinities: Record<string, string>;
    skillIcons: Record<string, string>;
    lore: Record<string, Pair>;
    skills: Record<string, Pair>;
  };
  links: {
    roles: Pair[];
    journal: Record<string, Pair>;
    profiles: Record<string, Pair>;
  };
  days: Record<string, readonly number[]>;
  events: EventRow[];
  requests: {
    main: Record<string, RequestInfo>;
    aigis: Record<string, RequestInfo>;
    word: { en: Word; pt: Word };
  };
  tartarus: { word: { en: Word[]; pt: Word[] } };
  abyss: {
    areas: Area[];
    floors: (readonly number[])[];
    word: { en: Word; pt: Word };
    social: Record<string, Pair>;
  };
  grid: readonly [w: number, h: number, path: string];
  difficulty: Record<string, Pair>;
  portraits: Record<string, readonly number[]>;
  saves: {
    atlas: Record<"c" | "a" | "en" | "pt", Record<string, Box>>;
    word: { en: unknown; pt: unknown };
  };
}

const EMPTY: P3RText = {
  sprites: {},
  spritesPt: {},
  names: {},
  places: {},
  arcana: [],
  personas: {
    videos: {},
    affinities: {},
    skillIcons: {},
    lore: {},
    skills: {},
  },
  links: { roles: [], journal: {}, profiles: {} },
  days: {},
  events: [],
  requests: {
    main: {},
    aigis: {},
    word: { en: [0, 0, ""], pt: [0, 0, ""] },
  },
  tartarus: { word: { en: [], pt: [] } },
  abyss: {
    areas: [],
    floors: [],
    word: { en: [0, 0, ""], pt: [0, 0, ""] },
    social: {},
  },
  grid: [0, 0, ""],
  difficulty: {},
  portraits: {},
  saves: {
    atlas: { c: {}, a: {}, en: {}, pt: {} },
    word: { en: null, pt: null },
  },
};

const isText = (value: unknown): value is P3RText =>
  isRecord(value) && isRecord(value.sprites) && isRecord(value.personas);

export const useP3RText = createGameText<P3RText>(EMPTY, isText);

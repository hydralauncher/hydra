import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

export type Pair = [en: string, pt: string];

export interface MetaphorQuestText {
  n: Pair;
  t: Record<string, Pair>;
  c: number;
  r: number;
  d?: [month: number, day: number];
  i?: [item: number, count: number];
  v?: number;
  m?: number;
}

export interface MetaphorSaveWords {
  q: string;
  pt: string;
  au: string;
  df: string[];
  wd: string[];
  tm: string[];
}

export interface MetaphorText {
  sheets: Record<string, string>;
  sprites: Record<
    string,
    [sheet: number, x: number, y: number, w: number, h: number]
  >;
  days: number[];
  events: [month: number, day: number, en: string, pt: string][];
  ranges: [
    month: number,
    day: number,
    endMonth: number,
    endDay: number,
    en: string,
    pt: string,
  ][];
  thresholds: number[][];
  titles: Pair[][];
  archetypes: Record<string, Pair>;
  archetypeHelp: Record<string, Pair>;
  followers: {
    id: number;
    name: string;
    bust: string;
    arch: number;
    archName: string;
  }[];
  followerHelp: Record<string, Pair>;
  bonds: Record<string, [rank: number, name: Pair, help: Pair][]>;
  gearHelp: Record<string, Pair>;
  itemHelp: Record<string, Pair>;
  weapons: Record<string, string>;
  names: Record<string, string>;
  places: Record<string, Pair>;
  saves: { en: MetaphorSaveWords; pt: MetaphorSaveWords };
  loadTitle: Record<"en" | "pt", [id: string, w: number, h: number]>;
  atlas: Record<string, [x: number, y: number, w: number, h: number]>;
  cursor: { w: number; h: number; e: number; n: number };
  quests: Record<string, MetaphorQuestText>;
  rewards: Record<string, [icon: string, name: Pair, help: Pair]>;
  questText: Record<string, Pair>;
  questKinds: Pair[];
  eye: number[];
}

const EMPTY: MetaphorText = {
  sheets: {},
  sprites: {},
  days: [],
  events: [],
  ranges: [],
  thresholds: [],
  titles: [],
  archetypes: {},
  archetypeHelp: {},
  followers: [],
  followerHelp: {},
  bonds: {},
  gearHelp: {},
  itemHelp: {},
  weapons: {},
  names: {},
  places: {},
  saves: {
    en: { q: "", pt: "", au: "", df: [], wd: [], tm: [] },
    pt: { q: "", pt: "", au: "", df: [], wd: [], tm: [] },
  },
  loadTitle: { en: ["", 0, 0], pt: ["", 0, 0] },
  atlas: {},
  cursor: { w: 0, h: 0, e: 0, n: 1 },
  quests: {},
  rewards: {},
  questText: {},
  questKinds: [],
  eye: [],
};

const isText = (value: unknown): value is MetaphorText =>
  isRecord(value) &&
  Object.keys(EMPTY).every((key) => isRecord(value[key]) || key in value) &&
  isRecord(value.sprites) &&
  isRecord(value.sheets);

export const hasText = (text: MetaphorText) =>
  Object.keys(text.sprites).length > 0;

export const useMetaphorText = createGameText(EMPTY, isText);

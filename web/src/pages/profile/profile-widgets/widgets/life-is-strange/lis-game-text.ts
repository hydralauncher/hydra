import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

export type SpriteRect = [
  atlas: string,
  x: number,
  y: number,
  w: number,
  h: number,
];

export type PageText = [
  id: string,
  x: number,
  y: number,
  rotate: number,
  width: number,
  needs: string[],
  hides: string[],
];

export type PageSticker = [
  art: string,
  x: number,
  y: number,
  w: number,
  h: number,
  needs: string[],
  hides: string[],
];

export interface JournalPage {
  e: number;
  n: number;
  t: PageText[];
  o: PageSticker[];
}

export interface LisData {
  pages: JournalPage[];
  fk: Record<string, [choice: string, outcome: string]>;
  cho: Record<string, [art: string, outcomes: string[]]>;
  pts: [number, number][];
  stat: Record<string, string>;
  cht: Record<
    string,
    [id: string, x: number, y: number, rotate: number, width: number][]
  >;
  slots: Record<string, string>;
  thumbs: string[];
  sp: Record<string, SpriteRect>;
  as: Record<string, [number, number]>;
  scn: [episode: number, code: string, art: string, name: string][];
  photoIds: Record<string, string>;
}

export interface LisText {
  ept: string[];
  sc: string[];
  c: Record<string, string[]>;
  j: Record<string, string>;
  b: Record<string, string>;
  nm: Record<string, string>;
  cons: string;
  u?: Record<string, string>;
}

const EMPTY_DATA: LisData = {
  pages: [],
  fk: {},
  cho: {},
  pts: [],
  stat: {},
  cht: {},
  slots: {},
  thumbs: [],
  sp: {},
  as: {},
  scn: [],
  photoIds: {},
};

const EMPTY_TEXT: LisText = {
  ept: [],
  sc: [],
  c: {},
  j: {},
  b: {},
  nm: {},
  cons: "",
};

const isData = (value: unknown): value is LisData =>
  isRecord(value) &&
  Object.entries(EMPTY_DATA).every(([key, empty]) =>
    Array.isArray(empty) ? Array.isArray(value[key]) : isRecord(value[key])
  );

const isText = (value: unknown): value is LisText =>
  isRecord(value) &&
  Array.isArray(value.ept) &&
  Array.isArray(value.sc) &&
  ["c", "j", "b", "nm"].every((key) => isRecord(value[key]));

export const useLisData = createGameText(EMPTY_DATA, isData);

export const useLisGameText = createGameText(EMPTY_TEXT, isText);

export function textLanguage(language: string | undefined): string {
  const value = (language || "en").toLowerCase();
  if (value.startsWith("pt")) return "pt-BR";
  if (value.startsWith("es")) {
    return value === "es" || value === "es-es" ? "es" : "es-419";
  }
  if (value.startsWith("zh")) return "zh-Hans";
  const base = value.split("-")[0];
  return ["fr", "de", "it", "ru", "ja"].includes(base) ? base : "en";
}

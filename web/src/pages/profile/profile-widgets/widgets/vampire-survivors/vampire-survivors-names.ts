import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

export type Frame = [x: number, y: number, w: number, h: number];

export type SheetName =
  "icons" | "chars" | "enemies" | "bgs" | "stages" | "arcana" | "loot";

export interface LanguageNames {
  ui: Record<string, string>;
  char: Record<string, string>;
  weapon: Record<string, string>;
  power: Record<string, [name: string, description: string]>;
  arcana: Record<string, [name: string, description: string]>;
  stage: Record<string, string>;
  enemy: Record<string, string>;
}

export interface VampireSurvivorsNames {
  atlas: Partial<Record<SheetName, Record<string, Frame>>>;
  weapons: Record<string, string>;
  items: Record<string, string>;
  powers: [id: string, icon: string, max: number, hidden: number][];
  characters: Record<
    string,
    [weapon: string | null, skins: Record<string, string[]>]
  >;
  enemies: [id: string, sprite: string, ids: string[], stage: string][];
  arcanas: [number: number, sprite: string][];
  stages: Record<string, [sprite: string, background: string]>;
  lang: Record<string, LanguageNames>;
}

const TABLES = [
  "atlas",
  "weapons",
  "items",
  "characters",
  "stages",
  "lang",
] as const;
const LISTS = ["powers", "enemies", "arcanas"] as const;

const EMPTY: VampireSurvivorsNames = {
  atlas: {},
  weapons: {},
  items: {},
  powers: [],
  characters: {},
  enemies: [],
  arcanas: [],
  stages: {},
  lang: {},
};

const isNames = (value: unknown): value is VampireSurvivorsNames =>
  isRecord(value) &&
  TABLES.every((table) => isRecord(value[table])) &&
  LISTS.every((list) => Array.isArray(value[list]));

export const hasNames = (names: VampireSurvivorsNames) =>
  Boolean(names.lang.en);

export const useVampireSurvivorsNames = createGameText(EMPTY, isNames);

const GAME_LANGUAGES: Record<string, string> = {
  pt: "pt-BR",
  zh: "zh-CN",
};

export function gameLanguage(
  names: VampireSurvivorsNames,
  language: string
): LanguageNames {
  const base = language.split("-")[0];
  return (
    names.lang[language] ??
    names.lang[GAME_LANGUAGES[base] ?? base] ??
    names.lang.en
  );
}

export function gameName<T extends keyof LanguageNames>(
  names: VampireSurvivorsNames,
  language: string,
  table: T,
  id: string
): LanguageNames[T][string] | undefined {
  const local = gameLanguage(names, language)?.[table] as
    Record<string, LanguageNames[T][string]> | undefined;
  const english = names.lang.en?.[table] as
    Record<string, LanguageNames[T][string]> | undefined;
  return local?.[id] ?? english?.[id];
}

export const uiText = (
  names: VampireSurvivorsNames,
  language: string,
  id: string
) => (gameName(names, language, "ui", id) ?? "").replace(/\s*[:：]\s*$/, "");

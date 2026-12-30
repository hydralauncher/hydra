import { createGameText } from "../slot-game/game-text";

export interface TerrariaLang {
  item: Record<string, [string, string]>;
  prefix: Record<string, string>;
  npc: Record<string, string>;
  town: Record<string, string>;
  boss: string[];
  eater: string;
  ui: Record<string, string>;
  dryad: Record<string, string>;
}

export interface TerrariaText {
  rect: Record<string, [number, number, number, number]>;
  rare: Record<string, number>;
  defense: Record<string, number>;
  prefixRare: Record<string, number>;
  prefixDefense: Record<string, number>;
  bannerCount: number;
  banners: Record<string, [number, string]>;
  langs: Record<string, TerrariaLang>;
}

const EMPTY: TerrariaText = {
  rect: {},
  rare: {},
  defense: {},
  prefixRare: {},
  prefixDefense: {},
  bannerCount: 0,
  banners: {},
  langs: {},
};

const isText = (value: unknown): value is TerrariaText => {
  if (!value || typeof value !== "object") return false;
  const text = value as Partial<TerrariaText>;
  return Boolean(text.rect && text.langs?.["en-US"]);
};

export const useTerrariaText = createGameText(EMPTY, isText);

export const hasTerrariaText = (text: TerrariaText) =>
  Boolean(text.langs["en-US"]);

export function gameLang(text: TerrariaText, language: string) {
  const wanted = language.toLowerCase();
  const keys = Object.keys(text.langs);
  const key = wanted.startsWith("zh")
    ? "zh-Hans"
    : (keys.find((entry) => entry.toLowerCase() === wanted) ??
      keys.find((entry) => entry.slice(0, 2) === wanted.slice(0, 2)) ??
      "en-US");
  return text.langs[key] ?? text.langs["en-US"];
}

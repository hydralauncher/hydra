import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

interface CupheadGameText {
  en: Record<string, unknown>;
  pt: Record<string, unknown>;
}

const EMPTY_TEXT: CupheadGameText = { en: {}, pt: {} };

const isGameText = (value: unknown): value is CupheadGameText =>
  isRecord(value) && isRecord(value.en) && isRecord(value.pt);

const useGameText = createGameText(EMPTY_TEXT, isGameText);

const own = (table: unknown, key: string): unknown =>
  isRecord(table) && Object.hasOwn(table, key) ? table[key] : null;

const stringOf = (table: unknown, key: string): string | null => {
  const value = own(table, key);
  return typeof value === "string" ? value : null;
};

const UI_FALLBACKS: Readonly<Record<string, readonly [string, number?]>> = {
  W1: ["widget_cup_ui_isle", 1],
  W2: ["widget_cup_ui_isle", 2],
  W3: ["widget_cup_ui_isle", 3],
  W4: ["widget_cup_ui_isle_final"],
  WD: ["widget_cup_ui_isle", 4],
  CL1: ["widget_cup_ui_world", 1],
  CL2: ["widget_cup_ui_world", 2],
  CL3: ["widget_cup_ui_world", 3],
  CLF: ["widget_cup_ui_finale"],
  CLD: ["widget_cup_ui_dlc"],
  clT: ["widget_cup_ui_checklist"],
  clist: ["widget_cup_ui_contract_list"],
  listL: ["widget_cup_ui_list"],
  noneW: ["widget_cup_ui_none"],
  noneS: ["widget_cup_ui_none"],
  noneC: ["widget_cup_ui_none"],
  contract: ["widget_cup_ui_contract"],
  nocontract: ["widget_cup_ui_no_contract"],
  time: ["widget_cup_ui_time"],
  grade: ["widget_cup_ui_grade"],
  coins: ["widget_cup_ui_coins"],
  simple: ["widget_cup_ui_simple"],
  regular: ["widget_cup_ui_regular"],
  expert: ["widget_cup_ui_expert"],
  wA: ["widget_cup_ui_shot_a"],
  wB: ["widget_cup_ui_shot_b"],
  super: ["widget_cup_ui_super"],
  charm: ["widget_cup_ui_charm"],
  results: ["widget_cup_ui_results"],
  skill: ["widget_cup_ui_skill"],
  main: ["widget_cup_ui_main"],
  dlc: ["widget_cup_ui_dlc"],
  ach: ["widget_cup_ui_achievements"],
  noach: ["widget_cup_ui_no_achievement"],
};

const uiFallback = (t: TFunction, key: string) => {
  const slot = /^slot([CM])(\d)$/.exec(key);
  if (slot) {
    const player = slot[1] === "M" ? "Mugman" : "Cuphead";
    return `${player} ${String.fromCodePoint(65 + Number(slot[2]))}`;
  }
  const fallback = UI_FALLBACKS[key];
  return fallback ? t(fallback[0], { number: fallback[1] }) : "";
};

const titleCase = (value: string) =>
  value.replaceAll("_", " ").replaceAll(/\b\w/g, (c) => c.toUpperCase());

export interface CupheadText {
  ready: boolean;
  lang: "en" | "pt";
  game: (key: string) => string;
  level: (key: string) => string;
  levelNames: (key: string) => string[];
  item: (key: string, part: "name" | "subtext" | "description") => string;
  quote: (key: string) => string | null;
  achievements: readonly string[];
  achievement: (id: string, part: "name" | "description") => string;
  date: (ms: number) => string;
  number: (value: number) => string;
}

export function useCupheadText(assetsBaseUrl: string): CupheadText {
  const { t, i18n } = useTranslation("user_profile");
  const gameText = useGameText(assetsBaseUrl);
  const lang = i18n.language?.toLowerCase().startsWith("pt") ? "pt" : "en";
  const read = (table: string, key: string) =>
    stringOf(own(gameText?.[lang], table), key) ??
    stringOf(own(gameText?.en, table), key);
  const itemPart = (key: string, part: string) =>
    stringOf(own(own(gameText?.[lang], "items"), key), part) ??
    stringOf(own(own(gameText?.en, "items"), key), part);
  const achievementPart = (id: string, part: string) =>
    stringOf(own(own(gameText?.[lang], "achievements"), id), part) ??
    stringOf(own(own(gameText?.en, "achievements"), id), part);
  const listed = own(gameText?.en, "achievements");
  const locale = lang === "pt" ? "pt-BR" : "en-US";
  const formatter = new Intl.NumberFormat(locale);
  const dates = new Intl.DateTimeFormat(locale, {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
  return {
    ready: gameText !== null,
    lang,
    game: (key) => read("ui", key) ?? uiFallback(t, key),
    level: (key) => read("levels", key) || titleCase(key),
    levelNames: (key) => [
      read("levels", key) || titleCase(key),
      stringOf(own(gameText?.en, "levels"), key) || titleCase(key),
    ],
    item: (key, part) =>
      itemPart(key, part) ??
      (part === "name" ? key.replaceAll("_", " ").toUpperCase() : ""),
    quote: (key) => read("quotes", key) || null,
    achievements: isRecord(listed) ? Object.keys(listed) : [],
    achievement: (id, part) =>
      achievementPart(id, part) ?? (part === "name" ? id : ""),
    date: (ms) => dates.format(ms),
    number: (value) => formatter.format(value),
  };
}

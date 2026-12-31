import { useTranslation } from "react-i18next";
import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";
import {
  HK_JOURNAL,
  HK_PANTHEONS,
  HK_UI_KEYS,
  HK_ZONE_ART,
} from "./hollow-knight-game-text";

type Lang = "en" | "pt";

interface HkGameText {
  en: Record<string, unknown>;
  pt: Record<string, unknown>;
}

const EMPTY_TEXT: HkGameText = { en: {}, pt: {} };

const isGameText = (value: unknown): value is HkGameText =>
  isRecord(value) && isRecord(value.en) && isRecord(value.pt);

const useGameText = createGameText(EMPTY_TEXT, isGameText);

const own = (table: unknown, key: string): unknown =>
  isRecord(table) && Object.hasOwn(table, key) ? table[key] : null;

const textOf = (table: unknown, key: string): string | null => {
  const value = own(table, key);
  return typeof value === "string" && value ? value : null;
};

const EXTRA_PREFIX = /^(PANE|INV_NAME|CHARM_TXT|PROFILE|BINDING)_/;

export type HkJournalRow = (typeof HK_JOURNAL)[number];

export interface HkMapAreaText {
  name: string;
  lines: [number, string][];
}

const isMapLine = (value: unknown): value is [number, string] =>
  Array.isArray(value) &&
  typeof value[0] === "number" &&
  typeof value[1] === "string";

export interface HollowKnightText {
  ready: boolean;
  lang: Lang;
  game: (key: string, en: string) => string;
  extra: (key: string) => string;
  ui: (en: keyof typeof HK_UI_KEYS, ...args: (string | number)[]) => string;
  sentence: (value: string) => string;
  charmName: (id: string) => string;
  charmDescription: (id: string) => string;
  areaName: (zone: string | null) => string;
  areaArt: (zone: string | null) => string;
  journalName: (row: HkJournalRow) => string;
  journalText: (id: string, field: string) => string;
  mapArea: (id: string) => HkMapAreaText;
  pantheonIndex: (id: string) => number;
  pantheonTitle: (id: string) => string;
  killLine: (left: number) => string;
  achievementName: (id: string) => string;
  achievementDescription: (id: string) => string;
  achievementUi: (key: "title" | "secretTitle" | "secretDesc") => string;
  int: (value: number) => string;
  date: (seconds: number) => string;
  time: (seconds: number) => string;
  clock: (seconds: number) => string;
}

const AREA_FALLBACK = "kings_pass";

const titleCase = (value: string) =>
  value.replaceAll("_", " ").replaceAll(/\b\w/g, (c) => c.toUpperCase());

const extraFallback = (key: string) => {
  const pantheon = /^PANTHEON_(SUPER|MAIN)_(\d)$/.exec(key);
  if (!pantheon) return titleCase(key.replace(EXTRA_PREFIX, "").toLowerCase());
  const words = (HK_PANTHEONS[Number(pantheon[2]) - 1] ?? "").split("_");
  const part = pantheon[1] === "MAIN" ? words.slice(-1) : words.slice(0, -1);
  return titleCase(part.join(" "));
};

const isSpace = (char: string) => char.trim() === "";

const collapseBreaks = (value: string) => {
  let out = "";
  let i = 0;
  while (i < value.length) {
    if (!isSpace(value[i])) {
      out += value[i];
      i += 1;
      continue;
    }
    let end = i;
    while (end < value.length && isSpace(value[end])) end += 1;
    const run = value.slice(i, end);
    out += run.includes("\n") ? " " : run;
    i = end;
  }
  return out;
};

export const whole = (value: number) =>
  Math.max(0, Math.floor(Number.isFinite(value) ? value : 0));

export function useHollowKnightText(assetsBaseUrl: string): HollowKnightText {
  const { t, i18n } = useTranslation("user_profile");
  const gameText = useGameText(assetsBaseUrl);
  const lang: Lang = i18n.language?.toLowerCase().startsWith("pt")
    ? "pt"
    : "en";
  const pt = lang === "pt";
  const sentence = (value: string) =>
    value.charAt(0) + value.slice(1).toLowerCase();
  const local = (table: string) => (pt ? own(gameText?.pt, table) : null);
  const english = (table: string) => own(gameText?.en, table);
  const field = (table: string, id: string, name: string) =>
    textOf(own(local(table), id), name) ??
    textOf(own(english(table), id), name);
  const extra = (key: string) =>
    textOf(own(gameText?.[lang], "extra"), key) ??
    textOf(english("extra"), key) ??
    extraFallback(key);
  const pantheonIndex = (id: string) =>
    HK_PANTHEONS.findIndex((pantheon) => pantheon === id) + 1;
  const locale = pt ? "pt-BR" : "en-US";
  const formatter = new Intl.NumberFormat(locale);
  const dateFormatter = new Intl.DateTimeFormat(i18n.language, {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  });
  const game = (key: string, en: string) =>
    textOf(local("ui"), key) ?? textOf(english("ui"), key) ?? en;

  const achievementUi = (key: string) =>
    textOf(local("achievementsUi"), key) ??
    textOf(english("achievementsUi"), key) ??
    "";

  return {
    ready: gameText !== null,
    lang,
    game,
    extra,
    ui: (en, ...args) => {
      const values: Record<string, string | number> = {};
      args.forEach((value, index) => {
        values[`a${index}`] = value;
      });
      return t(HK_UI_KEYS[en], values);
    },
    sentence,
    charmName: (id) => field("charms", id, "name") ?? id.replaceAll("_", " "),
    charmDescription: (id) => field("charms", id, "description") ?? "",
    areaName: (zone) => {
      if (!zone) return "Hallownest";
      const translated = textOf(local("areas"), zone);
      if (translated) return collapseBreaks(translated);
      return textOf(english("areas"), zone) ?? titleCase(zone);
    },
    areaArt: (zone) => textOf(HK_ZONE_ART, zone ?? "") ?? AREA_FALLBACK,
    journalName: (row) => field("journal", row[0], "name") ?? titleCase(row[0]),
    journalText: (id, name) => field("journal", id, name) ?? "",
    mapArea: (id) => {
      const lines = own(own(local("map") ?? english("map"), id), "lines");
      return {
        name: field("map", id, "name") ?? titleCase(id),
        lines: Array.isArray(lines) ? lines.filter(isMapLine) : [],
      };
    },
    pantheonIndex,
    pantheonTitle: (id) => {
      const index = pantheonIndex(id);
      if (!index) return "";
      const superTitle = sentence(extra(`PANTHEON_SUPER_${index}`));
      const mainTitle = sentence(extra(`PANTHEON_MAIN_${index}`));
      return `${superTitle} ${mainTitle}`;
    },
    killLine: (left) =>
      `${game("KILL_COUNT_1", "")} ${left} ${game("KILL_COUNT_2", "")}`.trim(),
    achievementName: (id) =>
      field("achievements", id, "name") ?? titleCase(id.toLowerCase()),
    achievementDescription: (id) => field("achievements", id, "desc") ?? "",
    achievementUi,
    int: (value) => formatter.format(whole(value)),
    date: (seconds) => {
      const date = new Date(seconds * 1000);
      return Number.isNaN(date.getTime()) ? "" : dateFormatter.format(date);
    },
    time: (seconds) => {
      const total = whole(seconds);
      const hours = Math.floor(total / 3600);
      const minutes = Math.floor((total % 3600) / 60);
      return hours ? `${hours}h ${minutes}m` : `${minutes}m`;
    },
    clock: (seconds) => {
      const total = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
      const minutes = Math.floor(total / 60);
      const rest = Math.floor(total % 60);
      return `${minutes}:${String(rest).padStart(2, "0")}`;
    },
  };
}

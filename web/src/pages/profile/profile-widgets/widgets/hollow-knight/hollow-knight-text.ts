import { useTranslation } from "react-i18next";
import {
  HK_CHARMS,
  HK_JOURNAL,
  HK_PANTHEONS,
  HK_PT,
  HK_UI_KEYS,
  HK_ZONES,
} from "./hollow-knight-game-text";

type Lang = "en" | "pt";

type Entry = { name?: string; description?: string; [key: string]: unknown };

const lookup = (table: unknown, key: string): Entry | null => {
  if (!table || typeof table !== "object") return null;
  const value = (table as Record<string, unknown>)[key];
  return value && typeof value === "object" ? (value as Entry) : null;
};

const textOf = (table: unknown, key: string): string | null => {
  if (!table || typeof table !== "object") return null;
  const value = (table as Record<string, unknown>)[key];
  return typeof value === "string" && value ? value : null;
};

export type HkJournalRow = (typeof HK_JOURNAL)[number];

export interface HollowKnightText {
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
  pantheonIndex: (id: string) => number;
  pantheonTitle: (id: string) => string;
  killLine: (left: number) => string;
  int: (value: number) => string;
  time: (seconds: number) => string;
  clock: (seconds: number) => string;
}

const AREA_FALLBACK = "kings_pass";

const titleCase = (value: string) =>
  value.replaceAll("_", " ").replaceAll(/\b\w/g, (c) => c.toUpperCase());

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

export function useHollowKnightText(): HollowKnightText {
  const { t, i18n } = useTranslation("user_profile");
  const lang: Lang = i18n.language?.toLowerCase().startsWith("pt")
    ? "pt"
    : "en";
  const pt = lang === "pt";
  const sentence = (value: string) =>
    value.charAt(0) + value.slice(1).toLowerCase();
  const extra = (key: string) => {
    const entry = lookup(HK_PT.extra, key);
    const value = entry?.[lang];
    return typeof value === "string" ? value : "";
  };
  const pantheonIndex = (id: string) =>
    HK_PANTHEONS.findIndex((row) => row[0] === id) + 1;
  const zoneOf = (zone: string | null) =>
    zone
      ? (lookup(HK_ZONES, zone) as unknown as readonly string[] | null)
      : null;
  const formatter = new Intl.NumberFormat(pt ? "pt-BR" : "en-US");
  const game = (key: string, en: string) => (pt && textOf(HK_PT.ui, key)) || en;

  return {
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
    charmName: (id) =>
      (pt && lookup(HK_PT.charms, id)?.name) ||
      (lookup(HK_CHARMS, id) as unknown as readonly string[] | null)?.[0] ||
      id.replaceAll("_", " "),
    charmDescription: (id) =>
      (pt && lookup(HK_PT.charms, id)?.description) ||
      (lookup(HK_CHARMS, id) as unknown as readonly string[] | null)?.[1] ||
      "",
    areaName: (zone) => {
      const english =
        zoneOf(zone)?.[0] ?? (zone ? titleCase(zone) : "Hallownest");
      const translated =
        pt && zone ? textOf(HK_PT.mapZones, zone.toUpperCase()) : null;
      return translated ? collapseBreaks(translated) : english;
    },
    areaArt: (zone) => zoneOf(zone)?.[1] ?? AREA_FALLBACK,
    journalName: (row) => (pt && lookup(HK_PT.journal, row[0])?.name) || row[1],
    journalText: (id, field) => {
      if (!pt) return "";
      const value = lookup(HK_PT.journal, id)?.[field];
      return typeof value === "string" ? value : "";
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
      `${game("KILL_COUNT_1", "Defeat")} ${left} ${game("KILL_COUNT_2", "more to decipher the Hunter’s notes.")}`,
    int: (value) => formatter.format(whole(value)),
    time: (seconds) => {
      const total = whole(seconds);
      const hours = Math.floor(total / 3600);
      const minutes = Math.floor((total % 3600) / 60);
      return `${hours}h ${String(minutes).padStart(2, "0")}m`;
    },
    clock: (seconds) => {
      const total = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
      const minutes = Math.floor(total / 60);
      const rest = Math.floor(total % 60);
      return `${minutes}:${String(rest).padStart(2, "0")}`;
    },
  };
}

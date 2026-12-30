import { createContext, useContext } from "react";
import type { TFunction } from "i18next";
import { isRecord } from "../slot-game/slot-section";
import type { BmwTables, Item, Pair } from "./bmw-types";

export interface BmwView {
  base: string;
  tables: BmwTables;
  has: (name: string) => boolean;
  url: (name: string) => string;
  item: (id: unknown) => Item | undefined;
  T: (pair: Pair | null | undefined) => string;
  w: (key: string) => string;
  cw: (key: string) => string;
  t: TFunction<"user_profile">;
  language: string;
  nf: (value: unknown) => string;
}

export const BmwContext = createContext<BmwView | null>(null);

export const useBmw = () => useContext(BmwContext) as BmwView;

export const num = (value: unknown) =>
  Number.isFinite(Number(value)) ? Number(value) : 0;

export const list = <T>(value: unknown): T[] =>
  Array.isArray(value) ? (value as T[]) : [];

export const record = (value: unknown): Record<string, unknown> =>
  isRecord(value) ? value : {};

export const playtimeLabel = (seconds: unknown, { language, nf }: BmwView) => {
  const minutes = Math.floor(num(seconds) / 60);
  if (!/^(en|pt)/.test(language)) {
    const unit = (value: number, name: "hour" | "minute") =>
      new Intl.NumberFormat(language, {
        style: "unit",
        unit: name,
        unitDisplay: "narrow",
      }).format(value);
    if (minutes < 60) return unit(minutes, "minute");
    return [
      unit(Math.floor(minutes / 60), "hour"),
      unit(minutes % 60, "minute"),
    ].join(language.startsWith("zh") ? "" : " ");
  }
  return minutes >= 60
    ? `${nf(Math.floor(minutes / 60))}h ${String(minutes % 60).padStart(2, "0")}m`
    : `${minutes}m`;
};

export const clockLabel = (seconds: unknown) =>
  [num(seconds) / 3600, (num(seconds) / 60) % 60, num(seconds) % 60]
    .map((part) => String(Math.floor(part)).padStart(2, "0"))
    .join(":");

export const FIRST_CHAPTER = 10;
export const LAST_CHAPTER = 60;

export const chapterId = (chapter: unknown) => {
  const current = record(chapter);
  return Math.min(
    LAST_CHAPTER,
    Math.max(
      FIRST_CHAPTER,
      num(current.currentId) || num(current.current) * 10 || FIRST_CHAPTER
    )
  );
};

export const paragraphsOf = (texts: string[]) =>
  texts.join("\n").replaceAll(/\n+/g, "\n");

/* The plain file holds English and Portuguese, the others English and their own language. */
export const languageFile = (name: string, language: string) => {
  const own = /^(ru|es|zh)/.exec(language);
  return own ? `${name}-${own[0]}.json` : `${name}.json`;
};

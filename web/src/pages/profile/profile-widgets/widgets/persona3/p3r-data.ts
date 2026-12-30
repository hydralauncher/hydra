import { isRecord } from "../slot-game/slot-section";
import type { Raw } from "../slot-game/raw-read";
import { gameName, type P3RView } from "./p3r-kit";

export const readText = (source: Raw, key: string): string => {
  const value = source[key];
  return typeof value === "string" ? value : "";
};

export const readRecord = (value: unknown): Raw =>
  isRecord(value) ? value : {};

export const heroName = (view: P3RView, value: unknown, aigis: boolean) => {
  if (aigis) return gameName(view, "Aigis");
  const name = readRecord(value);
  return [readText(name, "first"), readText(name, "last")]
    .filter(Boolean)
    .join(" ");
};

const WEEKDAYS = [
  "sunday",
  "monday",
  "tuesday",
  "wednesday",
  "thursday",
  "friday",
  "saturday",
];
export const WEEK_KEYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

const TIME_KEYS: Readonly<Record<string, string>> = {
  early_morning: "em",
  morning: "mo",
  am: "mo",
  noon: "lt",
  daytime: "dt",
  pm: "af",
  after_school: "as",
  night: "ev",
  evening: "ev",
  dark_hour: "dh",
  midnight: "ln",
};

export interface GameDate {
  month: number;
  day: number;
  weekday: number | null;
  timeKey: string | null;
}

export const readDate = (value: unknown): GameDate | null => {
  const date = readRecord(value);
  const month = Number(date.month);
  const day = Number(date.day);
  if (!(month >= 1 && month <= 12 && day >= 1 && day <= 31)) return null;
  const weekday = WEEKDAYS.indexOf(readText(date, "weekday"));
  return {
    month,
    day,
    weekday: weekday < 0 ? null : weekday,
    timeKey: TIME_KEYS[readText(date, "timeOfDay")] ?? null,
  };
};

export const readMoonAge = (value: unknown): number | null =>
  typeof value === "number" && value >= 0 && value <= 29 ? value : null;

export const moonIndex = (age: number) => (age + 29) % 30;

export const daysToFullMoon = (age: number) => (((15 - age) % 30) + 30) % 30;

export const calendarYear = (month: number) => (month >= 4 ? 2009 : 2010);

export const dayOrder = (month: number, day: number) =>
  (month >= 4 ? month - 4 : month + 8) * 40 + day;

export const shortDate = (view: P3RView, month: number, day: number) =>
  view.pt ? `${day}/${month}` : `${month}/${day}`;

export const weekdayName = (view: P3RView, index: number) =>
  new Intl.DateTimeFormat(view.locale, { weekday: "long" }).format(
    new Date(2024, 0, 7 + index)
  );

export const arcanaKey = (arcana: string) =>
  arcana === "Hanged Man" ? "Hanged" : arcana;

export const arcanaIndex = (view: P3RView, arcana: string) =>
  view.text.arcana.indexOf(arcanaKey(arcana));

export const arcanaName = (view: P3RView, arcana: string) => {
  const key = arcanaKey(arcana);
  return view.t(`widget_p3r_arcana_${key.toLowerCase()}`);
};

export const memberName = (view: P3RView, member: string, hero: string) => {
  if (member === "protagonist" || member === "aigisEpisode") return hero;
  return gameName(view, member.charAt(0).toUpperCase() + member.slice(1));
};

const MEMBERS = [
  "protagonist",
  "yukari",
  "junpei",
  "akihiko",
  "mitsuru",
  "fuuka",
  "aigis",
  "koromaru",
  "ken",
  "shinjiro",
  "metis",
  "aigisEpisode",
];

export const memberId = (member: string) => MEMBERS.indexOf(member) + 1;

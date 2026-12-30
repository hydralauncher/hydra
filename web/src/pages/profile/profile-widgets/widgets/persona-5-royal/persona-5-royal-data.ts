import {
  mapRecords,
  readNum,
  readOptionalNum,
  type Raw,
} from "../slot-game/raw-read";
import { isRecord } from "../slot-game/slot-section";
import type {
  DayRow,
  Palace,
  Persona5RoyalNames,
} from "./persona-5-royal-names";

const MONTH_DAYS = [30, 31, 30, 31, 31, 30, 31, 30, 31, 31, 28, 31];
const SCHOOL_START_MONTH = 4;
const SCHOOL_START_YEAR = 2016;
const DAY_MS = 86_400_000;
const SECONDS_IN_MINUTE = 60;
const MINUTES_IN_HOUR = 60;
const NO_SCHOOL = 1;
const FIRST_DAY = { month: 4, day: 9 };
const DAY_WITHOUT_SCHOOL = "Daytime";
const SCHOOL_TIMES = new Set(["Lunchtime", "Afternoon", "After School"]);
const FINAL_PALACE = "???";
const FINAL_RULER = "Maruki";

export const MAX_RANK = 10;
export const MAX_SOCIAL_RANK = 5;
export const SCHOOL_MONTHS = [4, 5, 6, 7, 8, 9, 10, 11, 12, 1, 2, 3];
export const SOCIAL_STATS = [
  "Knowledge",
  "Charm",
  "Proficiency",
  "Guts",
  "Kindness",
] as const;
export const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAY_IDS = [
  "sunday",
  "monday",
  "tuesday",
  "wednesday",
  "thursday",
  "friday",
  "saturday",
];
const TIMES: Readonly<Record<string, string>> = {
  early_morning: "Early Morning",
  morning: "Morning",
  lunchtime: "Lunchtime",
  afternoon: "Afternoon",
  after_school: "After School",
  evening: "Evening",
  late_night: "Late Night",
};
const DIFFICULTIES: Readonly<Record<string, string>> = {
  safe: "Safety",
  easy: "Easy",
  normal: "Normal",
  hard: "Hard",
  merciless: "Merciless",
};

export interface GameDate {
  month: number;
  day: number;
  weekday: string;
  time: string | null;
}

export interface SaveSlot {
  slot: number;
  date: GameDate | null;
  location: string;
  level: number;
  seconds: number;
  thieves: number;
  confidants: number;
  money: number | null;
  difficulty: string;
  newGamePlus: number;
  name: string;
}

export interface PersonaInfo {
  id: number;
  name: string;
  level: number;
  experience: number;
  stats: number[];
  skills: string[];
  trait: string;
}

export const readText = (source: Raw, key: string): string => {
  const value = source[key];
  return typeof value === "string" ? value.trim() : "";
};

export const amount = (value: number | null) =>
  value === null ? null : Math.max(0, Math.floor(value));

export const capital = (id: string) => id.charAt(0).toUpperCase() + id.slice(1);

export function yearDay(month: number, day: number): number {
  const index =
    (month + MONTH_DAYS.length - SCHOOL_START_MONTH) % MONTH_DAYS.length;
  return MONTH_DAYS.slice(0, index).reduce((sum, days) => sum + days, day - 1);
}

export const YEAR_DAYS = MONTH_DAYS.reduce((sum, days) => sum + days, 0);

export const playedDay = ({ month, day }: Pick<GameDate, "month" | "day">) =>
  yearDay(month, day) - yearDay(FIRST_DAY.month, FIRST_DAY.day) + 1;

export const yearOf = (month: number) =>
  month >= SCHOOL_START_MONTH ? SCHOOL_START_YEAR : SCHOOL_START_YEAR + 1;

export function dayRow(
  names: Persona5RoyalNames,
  month: number,
  day: number
): DayRow | null {
  const index = Math.round(
    (Date.UTC(yearOf(month), month - 1, day) -
      Date.UTC(SCHOOL_START_YEAR, SCHOOL_START_MONTH - 1, 1)) /
      DAY_MS
  );
  return names.days[index] ?? null;
}

export const isDayOff = (row: DayRow | null) => row?.[0] === NO_SCHOOL;

export const isNight = (time: string | null) =>
  time === "Evening" || time === "Late Night";

export function weatherAt(row: DayRow | null, time: string | null): string {
  if (!row) return "";
  if (isNight(time)) return row[3];
  return time === "Early Morning" || time === "Morning" ? row[1] : row[2];
}

export function readDate(
  value: unknown,
  names: Persona5RoyalNames
): GameDate | null {
  if (!isRecord(value)) return null;
  const month = readNum(value, "month");
  const day = readNum(value, "day");
  const weekday = WEEKDAYS[WEEKDAY_IDS.indexOf(readText(value, "weekday"))];
  const isDay = Number.isInteger(day) && day >= 1 && day <= 31;
  if (!SCHOOL_MONTHS.includes(month) || !isDay || !weekday) return null;
  const time = TIMES[readText(value, "timeOfDay")] ?? null;
  const isFree =
    time !== null &&
    SCHOOL_TIMES.has(time) &&
    isDayOff(dayRow(names, month, day));
  return { month, day, weekday, time: isFree ? DAY_WITHOUT_SCHOOL : time };
}

export const readDifficulty = (source: Raw) =>
  DIFFICULTIES[readText(source, "difficulty")] ?? "";

export const fullName = (source: Raw) =>
  [readText(source, "firstName"), readText(source, "lastName")]
    .filter(Boolean)
    .join(" ");

export const readSlots = (
  value: unknown,
  names: Persona5RoyalNames
): SaveSlot[] =>
  mapRecords(value, (item) => ({
    slot: readNum(item, "slot"),
    date: readDate(item.date, names),
    location: readText(item, "location"),
    level: readNum(item, "level"),
    seconds: readNum(item, "playTimeSeconds"),
    thieves: readNum(item, "thieves"),
    confidants: readNum(item, "confidants"),
    money: readOptionalNum(item, "money"),
    difficulty: readDifficulty(item),
    newGamePlus: readNum(item, "newGamePlus"),
    name: fullName(item),
  }));

export function readPersona(value: unknown): PersonaInfo | null {
  if (!isRecord(value)) return null;
  const skills = Array.isArray(value.skills) ? value.skills : [];
  const stats = Array.isArray(value.stats) ? value.stats : [];
  return {
    id: readNum(value, "id"),
    name: readText(value, "name"),
    level: readNum(value, "level"),
    experience: readNum(value, "experience"),
    stats: Array.from({ length: 5 }, (_, index) =>
      typeof stats[index] === "number" ? stats[index] : 0
    ),
    skills: skills.filter((name): name is string => typeof name === "string"),
    trait: readText(value, "trait"),
  };
}

export const hoursAndMinutes = (seconds: number) => {
  const minutes = Math.floor(Math.max(0, seconds) / SECONDS_IN_MINUTE);
  return {
    hours: Math.floor(minutes / MINUTES_IN_HOUR),
    minutes: String(minutes % MINUTES_IN_HOUR).padStart(2, "0"),
  };
};

export interface Target {
  palace: Palace;
  left: number;
  isInside: boolean;
}

const deadlineOf = (palace: Palace) => yearDay(palace[6], palace[7]);

export function targetOf(
  names: Persona5RoyalNames,
  date: GameDate,
  location: string
): Target {
  const place = names.locations[location] ?? location;
  const today = yearDay(date.month, date.day);
  const inside = names.palaces.find(([id]) => place.includes(id));
  const palace =
    inside ??
    names.palaces.find((item) => deadlineOf(item) >= today) ??
    names.palaces[names.palaces.length - 1];
  return {
    palace,
    left: deadlineOf(palace) - today,
    isInside: Boolean(inside),
  };
}

export const rulerOf = ([id]: Palace) =>
  id === FINAL_PALACE ? FINAL_RULER : id;

export const isFinal = ([id]: Palace) => id === FINAL_PALACE;

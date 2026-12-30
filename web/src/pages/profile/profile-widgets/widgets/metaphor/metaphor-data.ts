import { mapRecords, readNum, type Raw } from "../slot-game/raw-read";
import { isRecord } from "../slot-game/slot-section";

export const readText = (source: Raw, key: string): string => {
  const value = source[key];
  return typeof value === "string" ? value : "";
};

export const readRecord = (source: Raw, key: string): Raw | null => {
  const value = source[key];
  return isRecord(value) ? value : null;
};

export const amount = (source: Raw, key: string): number =>
  Math.max(0, Math.round(readNum(source, key)));

export interface Equipped {
  id: number;
  rank: number;
}

export const readArchetype = (value: unknown): Equipped | null =>
  isRecord(value) && amount(value, "id") > 0
    ? { id: amount(value, "id"), rank: amount(value, "rank") }
    : null;

export interface Vitals {
  level: number;
  hp: number;
  maxHp: number;
  mp: number;
  maxMp: number;
}

export const readVitals = (source: Raw): Vitals => ({
  level: amount(source, "level"),
  hp: amount(source, "hp"),
  maxHp: amount(source, "maxHp"),
  mp: amount(source, "mp"),
  maxMp: amount(source, "maxMp"),
});

export const STAT_KEYS = [
  "strength",
  "magic",
  "endurance",
  "agility",
  "luck",
] as const;
export const STAT_SHORT = ["St", "Ma", "En", "Ag", "Lu"];

export const readStats = (value: unknown): number[] | null =>
  isRecord(value) ? STAT_KEYS.map((key) => amount(value, key)) : null;

export const GEAR_KEYS = ["weapon", "armor", "subArmor", "accessory"] as const;

export const readGear = (value: unknown): string[] => {
  const source = isRecord(value) ? value : {};
  return GEAR_KEYS.map((key) => readText(source, key));
};

export const MEMBERS: Record<string, { id: number; name: string }> = {
  protagonist: { id: 1, name: "Protagonist" },
  strohl: { id: 2, name: "Strohl" },
  hulkenberg: { id: 3, name: "Hulkenberg" },
  heismay: { id: 4, name: "Heismay" },
  junah: { id: 5, name: "Junah" },
  eupha: { id: 6, name: "Eupha" },
  basilio: { id: 8, name: "Basilio" },
};

export interface SaveDay {
  dayIndex: number;
  month: number;
  day: number;
  weekday: string;
  timeOfDay: string;
}

export const readDay = (data: Raw): SaveDay => ({
  dayIndex: amount(data, "dayIndex"),
  month: amount(data, "month"),
  day: amount(data, "day"),
  weekday: readText(data, "weekday"),
  timeOfDay: readText(data, "timeOfDay"),
});

export interface Virtue {
  virtue: string;
  points: number;
  rank: number;
  title: string;
  nextRankAt: number;
}

export const VIRTUES = [
  "courage",
  "wisdom",
  "tolerance",
  "eloquence",
  "imagination",
];
export const VIRTUE_ICONS = ["courage", "knowledge", "people", "talk", "moral"];

export const readVirtues = (data: Raw): Virtue[] => {
  const known = new Map(
    mapRecords(data.virtues, (item): Virtue | null => ({
      virtue: readText(item, "virtue"),
      points: amount(item, "points"),
      rank: Math.min(5, Math.max(1, amount(item, "rank"))),
      title: readText(item, "title"),
      nextRankAt: amount(item, "nextRankAt"),
    })).map((virtue) => [virtue.virtue, virtue])
  );
  return VIRTUES.map(
    (virtue) =>
      known.get(virtue) ?? {
        virtue,
        points: 0,
        rank: 1,
        title: "",
        nextRankAt: 0,
      }
  );
};

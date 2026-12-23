import { isRecord } from "../slot-game/slot-section";
import type {
  CupheadAchievements,
  CupheadAchView,
  CupheadCoins,
  CupheadDeaths,
  CupheadDifficulty,
  CupheadEquip,
  CupheadGrade,
  CupheadLevel,
  CupheadLevels,
  CupheadList,
  CupheadResults,
  CupheadSlot,
  CupheadSlotCard,
} from "./cuphead-types";
import { CUPHEAD_GRADES } from "./cuphead-tables";

type Raw = Record<string, unknown>;

const num = (source: Raw, key: string): number => {
  const value = source[key];
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
};

const str = (source: Raw, key: string): string | null => {
  const value = source[key];
  return typeof value === "string" && value ? value : null;
};

const flag = (source: Raw, key: string) => source[key] === true;

const strings = (source: Raw, key: string): string[] => {
  const value = source[key];
  return Array.isArray(value)
    ? value.filter((item): item is string => typeof item === "string")
    : [];
};

const DIFFICULTIES = new Set(["simple", "regular", "expert"]);

const readLevel = (raw: Raw): CupheadLevel => {
  const grade = str(raw, "grade");
  const difficulty = str(raw, "difficulty");
  const time = raw.timeMs;
  return {
    played: flag(raw, "played"),
    completed: flag(raw, "completed"),
    grade:
      grade && (CUPHEAD_GRADES as readonly string[]).includes(grade)
        ? (grade as CupheadGrade)
        : null,
    difficulty:
      difficulty && DIFFICULTIES.has(difficulty)
        ? (difficulty as CupheadDifficulty)
        : null,
    timeMs: typeof time === "number" && time > 0 ? time : null,
  };
};

const readLevels = (source: Raw): CupheadLevels => {
  const value = source.levels;
  if (!isRecord(value)) return {};
  const out: Record<string, CupheadLevel> = {};
  for (const [key, raw] of Object.entries(value)) {
    if (isRecord(raw)) out[key] = readLevel(raw);
  }
  return out;
};

export const readCupheadSlots = (value: unknown): CupheadSlot[] | null => {
  if (!Array.isArray(value)) return null;
  return value.flatMap((item) => {
    if (!isRecord(item)) return [];
    const slot = num(item, "slot");
    if (!Number.isInteger(slot) || slot < 1) return [];
    return [
      {
        slot,
        hasStats: flag(item, "hasStats"),
        mugman: flag(item, "mugman"),
        basePercent: num(item, "basePercent"),
        dlcPercent: num(item, "dlcPercent"),
      },
    ];
  });
};

export const isUsableCupheadSlot = (slot: CupheadSlot) => slot.hasStats;

export const readSlotCards = (data: Raw): CupheadSlotCard[] => {
  const value = data.slots;
  if (!Array.isArray(value)) return [];
  return value.filter(isRecord).map((item) => ({
    slot: num(item, "slot"),
    empty: flag(item, "empty"),
    mugman: flag(item, "mugman"),
    basePercent: num(item, "basePercent"),
    dlcPercent: num(item, "dlcPercent"),
    map: str(item, "map"),
    devil: flag(item, "devil"),
  }));
};

export const readEquip = (data: Raw): CupheadEquip => ({
  mugman: flag(data, "mugman"),
  shotA: str(data, "shotA"),
  shotB: str(data, "shotB"),
  super: str(data, "super"),
  charm: str(data, "charm"),
  weapons: strings(data, "weapons"),
  supers: strings(data, "supers"),
  charms: strings(data, "charms"),
});

export const readList = (data: Raw): CupheadList => ({
  mugman: flag(data, "mugman"),
  ingredients: num(data, "ingredients"),
  levels: readLevels(data),
});

export const readDeaths = (data: Raw): CupheadDeaths => {
  const players = Array.isArray(data.players)
    ? data.players.filter(isRecord).map((item) => ({
        deaths: num(item, "deaths"),
        parries: num(item, "parries"),
      }))
    : [];
  return {
    mugman: flag(data, "mugman"),
    players,
    parries: typeof data.parries === "number" ? data.parries : null,
    levels: readLevels(data),
  };
};

export const readCoins = (data: Raw): CupheadCoins => {
  const levels: Record<string, number> = {};
  if (isRecord(data.levels)) {
    for (const [key, value] of Object.entries(data.levels)) {
      if (typeof value === "number" && Number.isFinite(value)) {
        levels[key] = value;
      }
    }
  }
  return {
    mugman: flag(data, "mugman"),
    base: num(data, "base"),
    baseMap: num(data, "baseMap"),
    dlc: num(data, "dlc"),
    dlcMap: num(data, "dlcMap"),
    money: num(data, "money"),
    spent: num(data, "spent"),
    levels,
  };
};

export const readResults = (data: Raw): CupheadResults => ({
  mugman: flag(data, "mugman"),
  levels: readLevels(data),
});

export const readAchievements = (data: Raw): CupheadAchievements => ({
  tracked: flag(data, "tracked"),
  earned: (Array.isArray(data.earned) ? data.earned : [])
    .filter(isRecord)
    .flatMap((item) => {
      const id = str(item, "id");
      const at = num(item, "earnedAtMs");
      return id ? [{ id, earnedAtMs: at > 0 ? at : null }] : [];
    }),
});

export const readAchView = (settings: Raw): CupheadAchView =>
  settings.view === "newest" ? "newest" : "medals";

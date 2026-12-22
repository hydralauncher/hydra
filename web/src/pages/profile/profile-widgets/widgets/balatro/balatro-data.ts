import type {
  BalatroCategory,
  BalatroConsumable,
  BalatroDeck,
  BalatroHand,
  BalatroJoker,
  BalatroSection,
  BalatroSlot,
  BalatroStake,
} from "./balatro-types";
import { isRecord, readSlotSection } from "../slot-game/slot-section";

type Raw = Record<string, unknown>;

export const readNumber = (source: Raw | null, key: string): number => {
  const value = source?.[key];
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
};

export const readString = (source: Raw | null, key: string): string | null => {
  const value = source?.[key];
  return typeof value === "string" && value ? value : null;
};

export const readFlag = (source: Raw | null, key: string): boolean =>
  source?.[key] === true;

const readList = <T>(
  source: Raw | null,
  key: string,
  parse: (item: Raw) => T | null
): T[] => {
  const value = source?.[key];
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!isRecord(item)) return [];
    const parsed = parse(item);
    return parsed ? [parsed] : [];
  });
};

const withId = <T>(item: Raw, build: (id: string) => T): T | null => {
  const id = readString(item, "id");
  return id ? build(id) : null;
};

const parseJoker = (item: Raw): BalatroJoker | null =>
  withId(item, (id) => ({
    id,
    rarity: Math.min(4, Math.max(1, readNumber(item, "rarity") || 1)),
    rounds: readNumber(item, "rounds"),
    wins: readNumber(item, "wins"),
    losses: readNumber(item, "losses"),
    highestStakeWon: readNumber(item, "highestStakeWon"),
  }));

export const readJokers = (source: Raw | null, key: string): BalatroJoker[] =>
  readList(source, key, parseJoker);

export const readJoker = (source: Raw | null, key: string) => {
  const value = source?.[key];
  return isRecord(value) ? parseJoker(value) : null;
};

export const readDecks = (source: Raw | null): BalatroDeck[] =>
  readList(source, "decks", (item) =>
    withId(item, (id) => ({
      id,
      wins: readNumber(item, "wins"),
      losses: readNumber(item, "losses"),
      highestStakeWon: readNumber(item, "highestStakeWon"),
    }))
  );

const CONSUMABLE_SETS = new Set(["tarot", "planet", "spectral"]);

export const readConsumables = (source: Raw | null): BalatroConsumable[] =>
  readList(source, "top", (item) => {
    const set = readString(item, "set");
    if (!set || !CONSUMABLE_SETS.has(set)) return null;
    return withId(item, (id) => ({
      id,
      set: set as BalatroConsumable["set"],
      count: readNumber(item, "count"),
    }));
  });

export const readHands = (source: Raw | null): BalatroHand[] =>
  readList(source, "hands", (item) =>
    withId(item, (id) => ({ id, count: readNumber(item, "count") }))
  );

export const readStakes = (source: Raw | null): BalatroStake[] =>
  readList(source, "stakes", (item) =>
    withId(item, (id) => ({
      id,
      wins: readNumber(item, "wins"),
      losses: readNumber(item, "losses"),
    }))
  );

export const readCategories = (source: Raw | null): BalatroCategory[] =>
  readList(source, "categories", (item) =>
    withId(item, (id) => ({
      id,
      discovered: readNumber(item, "discovered"),
      total: readNumber(item, "total"),
    }))
  );

export const readSlots = (value: unknown): BalatroSlot[] | null => {
  if (!Array.isArray(value)) return null;
  return value.flatMap((item) => {
    if (!isRecord(item)) return [];
    const slot = readNumber(item, "slot");
    if (!Number.isInteger(slot) || slot < 1) return [];
    return [
      {
        slot,
        hasStats: readFlag(item, "hasStats"),
        unlockAll: readFlag(item, "unlockAll"),
        wins: readNumber(item, "wins"),
        rounds: readNumber(item, "rounds"),
      },
    ];
  });
};

export const readSection = (value: unknown): BalatroSection | null => {
  const section = readSlotSection(value);
  if (!section || !isRecord(value)) return null;
  return { ...section, slots: readSlots(value.slots) };
};

export const isUsableSlot = (slot: BalatroSlot) =>
  slot.hasStats && !slot.unlockAll;

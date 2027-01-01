import { isRecord } from "../slot-game/slot-section";
import type {
  HkAchievements,
  HkCharm,
  HkCharms,
  HkGodhome,
  HkGrubs,
  HkJournal,
  HkJournalEntry,
  HkMap,
  HkPantheon,
  HkSlotCard,
  HkSlots,
  HollowKnightSlot,
} from "./hollow-knight-types";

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

const records = (source: Raw, key: string): Raw[] => {
  const value = source[key];
  return Array.isArray(value) ? value.filter(isRecord) : [];
};

const SNAKE_ID = /^[a-z0-9_]+$/;

const id = (source: Raw, key: string): string => {
  const value = str(source, key);
  return value && SNAKE_ID.test(value) ? value : "";
};

export const readHollowKnightSlots = (
  value: unknown
): HollowKnightSlot[] | null => {
  if (!Array.isArray(value)) return null;
  return value.flatMap((item) => {
    if (!isRecord(item)) return [];
    const slot = num(item, "slot");
    if (!Number.isInteger(slot) || slot < 1) return [];
    return [
      {
        slot,
        hasStats: flag(item, "hasStats"),
        completionPercent: Math.max(
          0,
          Math.floor(num(item, "completionPercent"))
        ),
        playTimeSeconds: num(item, "playTimeSeconds"),
        permadeathMode: num(item, "permadeathMode"),
      },
    ];
  });
};

export const isUsableHollowKnightSlot = (slot: HollowKnightSlot) =>
  slot.hasStats;

const MAX_NOTCHES = 11;
const MAX_CHARM_COST = 5;
const MAX_NOTCHES_USED = MAX_NOTCHES + MAX_CHARM_COST - 1;

const within = (value: number, max: number) =>
  Math.min(max, Math.max(0, Math.floor(value)));

const readSlotCard = (item: Raw): HkSlotCard => ({
  slot: num(item, "slot"),
  empty: flag(item, "empty"),
  completionPercent: Math.max(0, Math.floor(num(item, "completionPercent"))),
  playTimeSeconds: num(item, "playTimeSeconds"),
  permadeathMode: num(item, "permadeathMode"),
  godseekerMode: flag(item, "godseekerMode"),
  maxMasks: num(item, "maxMasks"),
  geo: num(item, "geo"),
  mapZone: id(item, "mapZone") || null,
});

export const readHkSlots = (data: Raw): HkSlots => ({
  slots: records(data, "slots").map(readSlotCard),
});

const readCharm = (item: Raw): HkCharm => ({
  number: num(item, "number"),
  id: id(item, "id"),
  owned: flag(item, "owned"),
  equipped: flag(item, "equipped"),
  cost: within(num(item, "cost"), MAX_CHARM_COST),
  new: flag(item, "new"),
  broken: flag(item, "broken"),
});

export const readHkCharms = (data: Raw): HkCharms => {
  const order = data.equippedOrder;
  return {
    notches: within(num(data, "notches"), MAX_NOTCHES),
    notchesUsed: within(num(data, "notchesUsed"), MAX_NOTCHES_USED),
    ownedCount: num(data, "ownedCount"),
    overcharmed: flag(data, "overcharmed"),
    royalCharmState: num(data, "royalCharmState"),
    equippedOrder: Array.isArray(order)
      ? order.filter(
          (value): value is number =>
            typeof value === "number" && Number.isInteger(value)
        )
      : [],
    list: records(data, "list")
      .map(readCharm)
      .filter((charm) => charm.id),
  };
};

const readEntry = (item: Raw): HkJournalEntry => ({
  id: id(item, "id"),
  killed: flag(item, "killed"),
  kills: num(item, "kills"),
  killsRequired: num(item, "killsRequired"),
  killsLeft: num(item, "killsLeft"),
  notes: flag(item, "notes"),
  new: flag(item, "new"),
});

export const readHkJournal = (data: Raw): HkJournal => ({
  hasJournal: flag(data, "hasJournal"),
  entriesCompleted: num(data, "entriesCompleted"),
  entriesTotal: num(data, "entriesTotal"),
  notesCompleted: num(data, "notesCompleted"),
  entries: records(data, "entries")
    .map(readEntry)
    .filter((entry) => entry.id),
});

const readPantheon = (item: Raw): HkPantheon => ({
  id: id(item, "id"),
  unlocked: flag(item, "unlocked"),
  completed: flag(item, "completed"),
  allBindings: flag(item, "allBindings"),
  noHits: flag(item, "noHits"),
  boundNail: flag(item, "boundNail"),
  boundShell: flag(item, "boundShell"),
  boundCharms: flag(item, "boundCharms"),
  boundSoul: flag(item, "boundSoul"),
});

export const readHkGodhome = (data: Raw): HkGodhome => {
  const run = isRecord(data.lastRun) ? data.lastRun : null;
  const pantheon = run ? id(run, "pantheon") : "";
  return {
    godseekerAwake: flag(data, "godseekerAwake"),
    pantheons: records(data, "pantheons")
      .map(readPantheon)
      .filter((item) => item.id),
    lastRun:
      run && pantheon
        ? {
            pantheon,
            timerSeconds: num(run, "timerSeconds"),
            knightDamaged: flag(run, "knightDamaged"),
          }
        : null,
  };
};

const UPPER_ID = /^[A-Z0-9_]+$/;

export const readHkAchievements = (data: Raw): HkAchievements => ({
  unlocked: records(data, "unlocked").flatMap((item) => {
    const value = str(item, "id");
    if (!value || !UPPER_ID.test(value)) return [];
    return [{ id: value, unlockedAt: num(item, "unlockedAt") }];
  }),
});

export const addLauncherAchievements = (
  data: Raw | null,
  launcher: readonly { name: string; unlockTime: number | null }[]
): Raw => {
  const times = new Map(
    readHkAchievements(data ?? {}).unlocked.map((item) => [
      item.id,
      item.unlockedAt,
    ])
  );
  for (const { name, unlockTime } of launcher) {
    const key = name.toUpperCase();
    // The save's times are in seconds, the launcher's in milliseconds.
    times.set(key, times.get(key) || Math.floor((unlockTime ?? 0) / 1000));
  }
  return {
    ...data,
    unlocked: Array.from(times, ([id, unlockedAt]) => ({ id, unlockedAt })),
  };
};

const ids = (source: Raw, key: string): string[] => {
  const value = source[key];
  return Array.isArray(value)
    ? value.filter(
        (item): item is string =>
          typeof item === "string" && SNAKE_ID.test(item)
      )
    : [];
};

export const readHkMap = (data: Raw): HkMap => ({
  hasMap: flag(data, "hasMap"),
  areaMaps: ids(data, "areaMaps"),
  areasVisited: ids(data, "areasVisited"),
  mappedPercent: Math.floor(
    Math.min(100, Math.max(0, num(data, "mappedPercent")))
  ),
  mapZone: id(data, "mapZone") || null,
});

export const GRUB_TOTAL = 46;

export const readHkGrubs = (data: Raw): HkGrubs => ({
  rescued: within(num(data, "rescued"), GRUB_TOTAL),
});

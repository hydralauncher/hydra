import type {
  Re4Case,
  Re4CaseItem,
  Re4CaseSize,
  Re4Character,
  Re4ItemKind,
  Re4Levels,
  Re4Mercenaries,
  Re4Save,
  Re4SaveKind,
  Re4Stage,
  Re4StageBest,
  Re4Story,
} from "./re4-types";
import { isRecord } from "../slot-game/slot-section";

type Raw = Record<string, unknown>;

export const RE4_SLOTS = 20;
export const RE4_STAGES: readonly Re4Stage[] = [
  "pueblo",
  "castle",
  "base",
  "waterworld",
];

const CHARACTERS: readonly Re4Character[] = [
  "leon",
  "ada",
  "krauser",
  "hunk",
  "wesker",
];
const SAVE_KINDS: readonly Re4SaveKind[] = [
  "typewriter",
  "chapter_end",
  "final",
  "new_round",
  "corrupt",
];
const ITEM_KINDS: readonly Re4ItemKind[] = [
  "weapon",
  "ammo",
  "grenade",
  "recovery",
  "weapon_part",
];
const CASE_SIZES: readonly Re4CaseSize[] = ["s", "m", "l", "xl"];
const CHAPTER = /^(?:[1-5]-[1-4]|sw-[1-5])$/;
const MAX_STARS = 5;
const ORIENTATIONS = 8;
const CHICAGO_TYPEWRITER = 52;
const HANDCANNON = 55;
const PRL_412 = 65;
const INFINITE_LAUNCHER = 109;
const UNLIMITED_WEAPONS: readonly number[] = [
  CHICAGO_TYPEWRITER,
  PRL_412,
  INFINITE_LAUNCHER,
];
const EXCLUSIVE_CAPACITY_LEVEL = 7;

const number = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value) ? Math.max(0, value) : 0;

const oneOf = <T extends string>(
  values: readonly T[],
  value: unknown
): T | null =>
  typeof value === "string" && (values as readonly string[]).includes(value)
    ? (value as T)
    : null;

const list = <T>(value: unknown, parse: (item: Raw) => T | null): T[] =>
  Array.isArray(value)
    ? value.flatMap((item) => {
        const parsed = isRecord(item) ? parse(item) : null;
        return parsed ? [parsed] : [];
      })
    : [];

const chapter = (value: unknown) =>
  typeof value === "string" && CHAPTER.test(value) ? value : null;

export const isRe4Slot = (value: unknown): value is number =>
  typeof value === "number" &&
  Number.isInteger(value) &&
  value >= 1 &&
  value <= RE4_SLOTS;

export const readRe4Saves = (value: unknown): Re4Save[] =>
  list(value, (item) =>
    isRe4Slot(item.slot) && item.kind !== "empty"
      ? {
          slot: item.slot,
          kind: oneOf(SAVE_KINDS, item.kind),
          chapter: chapter(item.chapter),
          saves: number(item.saves),
          playtimeSeconds: number(item.playtimeSeconds),
          round: number(item.round),
          professional: item.professional === true,
          savedAt: typeof item.savedAt === "string" ? item.savedAt : null,
        }
      : null
  );

export const isUsableSave = (save: Re4Save) => save.kind !== "corrupt";

export const newestSave = (saves: readonly Re4Save[]): Re4Save | null =>
  saves
    .filter(isUsableSave)
    .reduce<Re4Save | null>(
      (newest, save) =>
        !newest || (save.savedAt ?? "") >= (newest.savedAt ?? "")
          ? save
          : newest,
      null
    );

export const readStory = (data: Raw): Re4Story => ({
  separateWays: data.separateWays === true,
  cleared: data.cleared === true,
  completedChapter: chapter(data.completedChapter),
  playtimeSeconds: number(data.playtimeSeconds),
  hitRatio: Math.min(100, Math.floor(number(data.accuracyPercent))),
  kills: number(data.kills),
  deaths: number(data.deaths),
});

export const readMercenaries = (data: Raw): Re4Mercenaries => {
  const stages = list<Re4StageBest>(data.stages, (item) => {
    const stage = oneOf(RE4_STAGES, item.stage);
    if (!stage) return null;
    return {
      stage,
      character: oneOf(CHARACTERS, item.character) ?? "leon",
      score: Math.round(number(item.score)),
      stars: Math.min(MAX_STARS, Math.round(number(item.stars))),
    };
  });
  return { best: oneOf(RE4_STAGES, data.best), stages };
};

const readLevels = (value: unknown): Re4Levels | null =>
  isRecord(value)
    ? {
        firepower: number(value.firepower),
        firingSpeed: number(value.firingSpeed),
        reloadSpeed: number(value.reloadSpeed),
        capacity: number(value.capacity),
      }
    : null;

const hasUnlimitedAmmo = (id: number, levels: Re4Levels | null) =>
  UNLIMITED_WEAPONS.includes(id) ||
  (id === HANDCANNON && levels?.capacity === EXCLUSIVE_CAPACITY_LEVEL);

const readItem = (item: Raw): Re4CaseItem | null => {
  const columns = number(item.columns);
  const rows = number(item.rows);
  const orientation = number(item.orientation);
  if (!columns || !rows || orientation >= ORIENTATIONS) return null;
  const id = number(item.id);
  const levels = readLevels(item.levels);
  return {
    id,
    name: typeof item.name === "string" ? item.name : "",
    kind: oneOf(ITEM_KINDS, item.category),
    column: number(item.column),
    row: number(item.row),
    columns,
    rows,
    orientation,
    count: typeof item.count === "number" ? number(item.count) : null,
    hasUnlimitedAmmo: hasUnlimitedAmmo(id, levels),
    levels,
    equipped: item.equipped === true,
  };
};

export const readCase = (data: Raw): Re4Case | null => {
  const size = oneOf(CASE_SIZES, data.size);
  const columns = number(data.columns);
  const rows = number(data.rows);
  if (!size || !columns || !rows) return null;
  return {
    size,
    columns,
    rows,
    cellsUsed: number(data.cellsUsed),
    items: list(data.items, readItem),
  };
};

export const readOwnedCaps = (data: Raw): ReadonlySet<number> =>
  new Set(Array.isArray(data.owned) ? data.owned.map(number) : []);

import { isRecord } from "../slot-game/slot-section";
import type { VampireSurvivorsNames } from "./vampire-survivors-names";

type Raw = Record<string, unknown>;

const CHEST_SIZES = [5, 3, 1];
const SHOWN_SURVIVORS = 6;
const DARKANA_START = 22;
const MAX_EXTRA_RANKS = 5;

export const amount = (value: unknown): number =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0;

const list = (value: unknown): Raw[] =>
  Array.isArray(value) ? value.filter(isRecord) : [];

const counts = (value: unknown): Record<string, number> =>
  isRecord(value) ? (value as Record<string, number>) : {};

const own = <T>(table: Record<string, T>, id: unknown): T | undefined =>
  typeof id === "string" && Object.prototype.hasOwnProperty.call(table, id)
    ? table[id]
    : undefined;

export interface StartingWeapon {
  weapon: string;
  value: number;
  byRuns: boolean;
}

export interface TreasureValue {
  weapons: StartingWeapon[];
  gold: number;
  chests: number;
}

export function readTreasure(
  data: Raw,
  names: VampireSurvivorsNames
): TreasureValue | null {
  const characters = list(data.characters);
  const byRuns = characters.some((character) => amount(character.runs) > 0);
  const totals = new Map<string, { value: number; kills: number }>();
  for (const character of characters) {
    const weapon = own(names.characters, character.id)?.[0];
    if (!weapon || !own(names.weapons, weapon)) continue;
    const total = totals.get(weapon) ?? { value: 0, kills: 0 };
    total.value += amount(byRuns ? character.runs : character.clears);
    total.kills += amount(character.kills);
    totals.set(weapon, total);
  }
  const ranked = [...totals]
    .sort(([, a], [, b]) => b.value - a.value || b.kills - a.kills)
    .map(([weapon, { value }]) => ({ weapon, value, byRuns }));
  const used = ranked.filter((entry) => entry.value > 0);
  const shown = used.length ? used : ranked.slice(0, 1);
  const size = CHEST_SIZES.find((count) => shown.length >= count) ?? 0;
  const value = {
    weapons: shown.slice(0, size),
    gold: Math.floor(amount(data.goldEarned)),
    chests: amount(data.fiveItemChests),
  };
  return value.weapons.length || value.gold || value.chests ? value : null;
}

export interface Survivor {
  id: string;
  kills: number;
  minutes: number;
  eggs: number;
  clears: number;
  stage: string | null;
  skin: string | null;
}

export function readSurvivors(data: Raw): Survivor[] | null {
  const survivors = list(data.characters)
    .filter((character) => typeof character.id === "string")
    .slice(0, SHOWN_SURVIVORS)
    .map((character) => ({
      id: character.id as string,
      kills: amount(character.kills),
      minutes: amount(character.minutes),
      eggs: Math.round(amount(character.eggs)),
      clears: amount(character.clears),
      stage: typeof character.stage === "string" ? character.stage : null,
      skin: typeof character.skin === "string" ? character.skin : null,
    }));
  return survivors.length ? survivors : null;
}

export interface Enemy {
  id: string;
  sprite: string;
  stage: string;
  kills: number;
}

export function readBestiary(
  data: Raw,
  names: VampireSurvivorsNames
): Enemy[] | null {
  const kills = counts(data.kills);
  const enemies = names.enemies
    .map(([id, sprite, ids, stage]) => ({
      id,
      sprite,
      stage,
      kills: ids.reduce((total, key) => total + amount(own(kills, key)), 0),
    }))
    .filter((enemy) => enemy.kills > 0)
    .sort((a, b) => b.kills - a.kills);
  return enemies.length ? enemies : null;
}

export interface PowerUp {
  id: string;
  icon: string;
  ranks: number;
  max: number;
}

export interface PowerUpsValue {
  powers: PowerUp[];
  total: number;
}

export function readPowerUps(
  data: Raw,
  names: VampireSurvivorsNames
): PowerUpsValue {
  const ranks = counts(data.ranks);
  const extra = counts(data.extraRanks);
  const powers = names.powers
    .filter(
      ([id, , , hidden]) =>
        !hidden || amount(own(ranks, id)) || amount(own(extra, id))
    )
    .map(([id, icon, max]) => {
      const bought = amount(own(ranks, id));
      const known = max || Math.min(MAX_EXTRA_RANKS, amount(own(extra, id)));
      return { id, icon, ranks: bought, max: Math.max(known, bought, 1) };
    });
  return {
    powers,
    total: Object.values(ranks).reduce((sum, value) => sum + amount(value), 0),
  };
}

export interface ArcanaCard {
  number: number;
  sprite: string;
  isFound: boolean;
}

export interface ArcanasValue {
  cards: ArcanaCard[];
  found: number;
}

export function readArcanas(
  data: Raw,
  names: VampireSurvivorsNames
): ArcanasValue {
  const numbers = Array.isArray(data.numbers) ? data.numbers : [];
  const found = new Set(numbers.filter((n) => typeof n === "number"));
  const hasDarkana = [...found].some((number) => number >= DARKANA_START);
  const cards = names.arcanas
    .filter(
      ([number, sprite]) => names.atlas.arcana?.[sprite] || found.has(number)
    )
    .filter(([number]) => number < DARKANA_START || hasDarkana)
    .map(([number, sprite]) => ({
      number,
      sprite,
      isFound: found.has(number),
    }));
  return { cards, found: cards.filter((card) => card.isFound).length };
}

export interface StageRow {
  id: string;
  minutes: number;
  clears: number;
  runs: number;
  hyper: boolean;
}

export function readStages(
  data: Raw,
  names: VampireSurvivorsNames
): StageRow[] | null {
  const stages = list(data.stages)
    .filter(
      (stage) =>
        own(names.stages, stage.id) && own(names.lang.en.stage, stage.id)
    )
    .map((stage) => ({
      id: stage.id as string,
      minutes: amount(stage.minutes),
      clears: amount(stage.clears),
      runs: amount(stage.runs),
      hyper: stage.hyper === true,
    }));
  return stages.length ? stages : null;
}

export interface ResultsValue {
  seconds: number;
  kills: number;
  gold: number;
  chests: number;
  chickens: number;
  gems: number;
  eggs: number;
  runs: number;
}

export function readResults(data: Raw): ResultsValue | null {
  const value = {
    seconds: amount(data.survivedSeconds),
    kills: amount(data.enemiesKilled),
    gold: Math.floor(amount(data.goldEarned)),
    chests: amount(data.chests),
    chickens: amount(data.chickens),
    gems: amount(data.gems),
    eggs: Math.round(amount(data.goldenEggs)),
    runs: amount(data.runs),
  };
  return value.seconds || value.kills || value.gold ? value : null;
}

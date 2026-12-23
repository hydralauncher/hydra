import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

/** The game's own tables: ids to English names, in the order of the art. */
export interface DaveNames {
  fish: Record<string, [area: number, name: string]>;
  weapons: Record<string, [icon: string, name: string]>;
  dishes: Record<string, [name: string, price: number, canReachTen: number]>;
  bosses: number[];
  figures: number[];
  staff: number[];
}

const EMPTY: DaveNames = {
  fish: {},
  weapons: {},
  dishes: {},
  bosses: [],
  figures: [],
  staff: [],
};

const isNames = (value: unknown): value is DaveNames =>
  isRecord(value) &&
  isRecord(value.fish) &&
  isRecord(value.weapons) &&
  isRecord(value.dishes) &&
  Array.isArray(value.bosses) &&
  Array.isArray(value.figures) &&
  Array.isArray(value.staff);

/** False when the tables could not be loaded. */
export const hasNames = (names: DaveNames) => names.bosses.length > 0;

export const useDaveNames = createGameText(EMPTY, isNames);

import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

/** The game's own tables, in the order of the art, with English names. */
export interface NineSolsNames {
  bosses: [id: string, name: string, faceY: number][];
  jades: [id: string, name: string, cost: number][];
  skills: [id: string, name: string][];
  arrows: [name: string, levels: string[]][];
  nodes: [area: string, ids: string[]][];
  records: [id: string, name: string][];
}

const EMPTY: NineSolsNames = {
  bosses: [],
  jades: [],
  skills: [],
  arrows: [],
  nodes: [],
  records: [],
};

const isNames = (value: unknown): value is NineSolsNames =>
  isRecord(value) &&
  Object.keys(EMPTY).every((table) => Array.isArray(value[table]));

export const hasNames = (names: NineSolsNames) => names.bosses.length > 0;

export const useNineSolsNames = createGameText(EMPTY, isNames);

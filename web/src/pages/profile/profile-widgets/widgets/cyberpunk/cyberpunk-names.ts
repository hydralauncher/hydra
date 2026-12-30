import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

export interface CyberpunkNames {
  quests: Record<string, string>;
  implants: Record<string, string>;
  weapons: Record<string, string>;
  vehicles: Record<string, string>;
}

const EMPTY: CyberpunkNames = {
  quests: {},
  implants: {},
  weapons: {},
  vehicles: {},
};

const isNames = (value: unknown): value is CyberpunkNames =>
  isRecord(value) &&
  Object.keys(EMPTY).every((table) => isRecord(value[table]));

export const hasNames = (names: CyberpunkNames) =>
  Object.keys(names.quests).length > 0;

export const useCyberpunkNames = createGameText(EMPTY, isNames);

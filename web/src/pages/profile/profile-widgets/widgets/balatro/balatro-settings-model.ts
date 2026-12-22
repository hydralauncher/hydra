import {
  GAME_SLOTS,
  defaultGameSlot,
  normalizeSlotSettings,
  readSlotSetting,
} from "../slot-game/slot-settings";
import { isUsableSlot } from "./balatro-data";
import type { BalatroSlot } from "./balatro-types";

export const BALATRO_SLOTS = GAME_SLOTS;

export const readBalatroSlot = readSlotSetting;

export const defaultBalatroSlot = (
  slots: readonly BalatroSlot[] | null,
  active: number | null
): number => defaultGameSlot(slots, active, isUsableSlot);

export const hasUsableBalatroSlot = (slots: readonly BalatroSlot[] | null) =>
  Boolean(slots?.some(isUsableSlot));

export const normalizeBalatroSettings = normalizeSlotSettings;

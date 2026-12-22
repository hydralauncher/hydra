import { GAME_SLOTS, makeSlotSettings } from "../slot-game/slot-settings";
import { isUsableSlot } from "./balatro-data";
import type { BalatroSlot } from "./balatro-types";

export { GAME_SLOTS as BALATRO_SLOTS } from "../slot-game/slot-settings";

const slotSettings = makeSlotSettings(GAME_SLOTS);

export const normalizeBalatroSettings = slotSettings.normalize;

export const readBalatroSlot = slotSettings.read;

export const defaultBalatroSlot = (
  slots: readonly BalatroSlot[] | null,
  active: number | null
): number => slotSettings.defaultSlot(slots, active, isUsableSlot);

export const hasUsableBalatroSlot = (slots: readonly BalatroSlot[] | null) =>
  Boolean(slots?.some(isUsableSlot));

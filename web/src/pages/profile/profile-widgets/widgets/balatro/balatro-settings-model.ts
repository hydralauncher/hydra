import { defaultGameSlot } from "../slot-game/slot-settings";
import { isUsableSlot } from "./balatro-data";
import type { BalatroSlot } from "./balatro-types";

export {
  GAME_SLOTS as BALATRO_SLOTS,
  normalizeSlotSettings as normalizeBalatroSettings,
  readSlotSetting as readBalatroSlot,
} from "../slot-game/slot-settings";

export const defaultBalatroSlot = (
  slots: readonly BalatroSlot[] | null,
  active: number | null
): number => defaultGameSlot(slots, active, isUsableSlot);

export const hasUsableBalatroSlot = (slots: readonly BalatroSlot[] | null) =>
  Boolean(slots?.some(isUsableSlot));

import type { WidgetSettings } from "../../layout/layout-document";
import { readSlotSection } from "../slot-game/slot-section";
import { defaultGameSlot } from "../slot-game/slot-settings";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import {
  isUsableHollowKnightSlot,
  readHollowKnightSlots,
} from "./hollow-knight-data";
import {
  isHollowKnightType,
  type HollowKnightSection,
  type HollowKnightSlot,
} from "./hollow-knight-types";

export const HOLLOW_KNIGHT_SLOTS = [1, 2, 3, 4] as const;

export { normalizeSlotSettings as normalizeHollowKnightSettings } from "../slot-game/slot-settings";

export const defaultHollowKnightSlot = (
  slots: readonly HollowKnightSlot[] | null,
  active: number | null
) => defaultGameSlot(slots, active, isUsableHollowKnightSlot);

export const hasUsableHollowKnightSlot = (
  slots: readonly HollowKnightSlot[] | null
) => Boolean(slots?.some(isUsableHollowKnightSlot));

export const useHollowKnightSection = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean
): SlotSectionState<HollowKnightSection> =>
  useSlotSection(widgetId, settings, type, isEditing, readSlotSection);

export const useHollowKnightSlots =
  (): GameSlotsInfo<HollowKnightSlot> | null =>
    useGameSlots("hollow-knight", isHollowKnightType, readHollowKnightSlots);

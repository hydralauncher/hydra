import type { WidgetSettings } from "../../layout/layout-document";
import { readSlotSection } from "../slot-game/slot-section";
import { makeSlotSettings } from "../slot-game/slot-settings";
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

const slotSettings = makeSlotSettings(HOLLOW_KNIGHT_SLOTS);

export const normalizeHollowKnightSettings = slotSettings.normalize;

export const readHollowKnightSlot = slotSettings.read;

export const defaultHollowKnightSlot = (
  slots: readonly HollowKnightSlot[] | null,
  active: number | null
) => slotSettings.defaultSlot(slots, active, isUsableHollowKnightSlot);

export const hasUsableHollowKnightSlot = (
  slots: readonly HollowKnightSlot[] | null
) => Boolean(slots?.some(isUsableHollowKnightSlot));

export const useHollowKnightSection = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean
): SlotSectionState<HollowKnightSection> =>
  useSlotSection(
    widgetId,
    settings,
    type,
    isEditing,
    readSlotSection,
    readHollowKnightSlot
  );

export const useHollowKnightSlots =
  (): GameSlotsInfo<HollowKnightSlot> | null =>
    useGameSlots("hollow-knight", isHollowKnightType, readHollowKnightSlots);

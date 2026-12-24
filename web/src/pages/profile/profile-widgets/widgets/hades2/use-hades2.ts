import type { WidgetSettings } from "../../layout/layout-document";
import { readSlotSection, type SlotSection } from "../slot-game/slot-section";
import { makeSlotSettings } from "../slot-game/slot-settings";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { isUsableHades2Slot, readHades2Slots } from "./hades2-data";
import { isHades2Type, type Hades2Slot } from "./hades2-types";

export const HADES2_SLOTS = [1, 2, 3, 4] as const;

const STATS_KEY = "hades-2";

const slotSettings = makeSlotSettings(HADES2_SLOTS);

export const readHades2Slot = slotSettings.read;
export const normalizeHades2Settings = slotSettings.normalize;

export const defaultHades2Slot = (
  slots: readonly Hades2Slot[] | null,
  active: number | null
) => slotSettings.defaultSlot(slots, active, isUsableHades2Slot);

export const hasUsableHades2Slot = (slots: readonly Hades2Slot[] | null) =>
  Boolean(slots?.some(isUsableHades2Slot));

export const useHades2Section = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean
): SlotSectionState<SlotSection> =>
  useSlotSection(
    widgetId,
    settings,
    type,
    isEditing,
    readSlotSection,
    readHades2Slot
  );

export const useHades2Slots = (): GameSlotsInfo<Hades2Slot> | null =>
  useGameSlots(STATS_KEY, isHades2Type, readHades2Slots);

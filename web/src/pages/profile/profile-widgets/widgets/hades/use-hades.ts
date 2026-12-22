import type { WidgetSettings } from "../../layout/layout-document";
import { readSlotSection, type SlotSection } from "../slot-game/slot-section";
import { makeSlotSettings } from "../slot-game/slot-settings";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { isUsableHadesSlot, readHadesSlots } from "./hades-data";
import { isHadesType, type HadesSlot } from "./hades-types";

export const HADES_SLOTS = [1, 2, 3, 4] as const;

const slotSettings = makeSlotSettings(HADES_SLOTS);

export const normalizeHadesSettings = slotSettings.normalize;

export const readHadesSlot = slotSettings.read;

export const defaultHadesSlot = (
  slots: readonly HadesSlot[] | null,
  active: number | null
) => slotSettings.defaultSlot(slots, active, isUsableHadesSlot);

export const hasUsableHadesSlot = (slots: readonly HadesSlot[] | null) =>
  Boolean(slots?.some(isUsableHadesSlot));

export const useHadesSection = (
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
    readHadesSlot
  );

export const useHadesSlots = (): GameSlotsInfo<HadesSlot> | null =>
  useGameSlots("hades", isHadesType, readHadesSlots);

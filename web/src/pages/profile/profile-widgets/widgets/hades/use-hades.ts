import type { WidgetSettings } from "../../layout/layout-document";
import { readSlotSection, type SlotSection } from "../slot-game/slot-section";
import { defaultGameSlot } from "../slot-game/slot-settings";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { isUsableHadesSlot, readHadesSlots } from "./hades-data";
import { isHadesType, type HadesSlot } from "./hades-types";

export const HADES_SLOTS = [1, 2, 3, 4] as const;

export { normalizeSlotSettings as normalizeHadesSettings } from "../slot-game/slot-settings";

export const defaultHadesSlot = (
  slots: readonly HadesSlot[] | null,
  active: number | null
) => defaultGameSlot(slots, active, isUsableHadesSlot);

export const hasUsableHadesSlot = (slots: readonly HadesSlot[] | null) =>
  Boolean(slots?.some(isUsableHadesSlot));

export const useHadesSection = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean
): SlotSectionState<SlotSection> =>
  useSlotSection(widgetId, settings, type, isEditing, readSlotSection);

export const useHadesSlots = (): GameSlotsInfo<HadesSlot> | null =>
  useGameSlots("hades", isHadesType, readHadesSlots);

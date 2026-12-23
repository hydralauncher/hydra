import type { WidgetSettings } from "../../layout/layout-document";
import {
  isRecord,
  readSlotSection,
  type SlotSection,
} from "../slot-game/slot-section";
import {
  useGameSlots,
  useSlotSection,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { isDaveType } from "./dave-types";

const noSlot = () => null;

export const useDaveSection = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean
): SlotSectionState<SlotSection> =>
  useSlotSection(widgetId, settings, type, isEditing, readSlotSection, noSlot);

const readSaves = (value: unknown): boolean[] | null =>
  Array.isArray(value)
    ? value.map((save) => isRecord(save) && save.hasStats === true)
    : null;

/** Whether the owner has a Dave the Diver save; null until it is known. */
export function useHasDaveSave(): boolean | null {
  const saves = useGameSlots("dave-the-diver", isDaveType, readSaves);
  return saves ? saves.slots.includes(true) : null;
}

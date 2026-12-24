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
import { isRe7Type } from "./re7-types";

const noSlot = () => null;

export const useRe7Section = (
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

/** Whether the owner has a Resident Evil 7 save; null until it is known. */
export function useHasRe7Save(): boolean | null {
  const saves = useGameSlots("resident-evil-7", isRe7Type, readSaves);
  return saves ? saves.slots.includes(true) : null;
}

import type { WidgetSettings } from "../../layout/layout-document";
import { isRecord, readSlotSection, type SlotSection } from "./slot-section";
import {
  useGameSlots,
  useSlotSection,
  type ReadSlot,
  type SlotSectionState,
} from "./use-slot-section";

const noSlot = () => null;

/** The section of a widget. Without `readSlot`, it has no save slot to choose. */
export const useStatsSection = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean,
  readSlot: ReadSlot = noSlot
): SlotSectionState<SlotSection> =>
  useSlotSection(
    widgetId,
    settings,
    type,
    isEditing,
    readSlotSection,
    readSlot
  );

const readSaves = (value: unknown): boolean[] | null =>
  Array.isArray(value)
    ? value.map((save) => isRecord(save) && save.hasStats === true)
    : null;

/** Whether the owner has a save of the game; null until it is known. */
export function useHasGameSave(
  game: string,
  isType: (type: string) => boolean
): boolean | null {
  const saves = useGameSlots(game, isType, readSaves);
  return saves ? saves.slots.includes(true) : null;
}

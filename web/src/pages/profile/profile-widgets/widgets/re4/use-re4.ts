import type { WidgetSettings } from "../../layout/layout-document";
import { readSlotSection, type SlotSection } from "../slot-game/slot-section";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { isUsableSave, readRe4Saves } from "./re4-data";
import { readRe4Slot } from "./re4-settings-model";
import { isRe4Type, type Re4Save } from "./re4-types";

export const useRe4Section = (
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
    readRe4Slot
  );

export const useRe4Saves = (): GameSlotsInfo<Re4Save> | null =>
  useGameSlots("re4", isRe4Type, readRe4Saves);

export const hasUsableRe4Save = (saves: readonly Re4Save[] | null) =>
  Boolean(saves?.some(isUsableSave));

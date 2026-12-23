import type { WidgetSettings } from "../../layout/layout-document";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { readSection, readSlots } from "./balatro-data";
import { readBalatroSlot } from "./balatro-settings-model";
import {
  isBalatroType,
  type BalatroSection,
  type BalatroSlot,
} from "./balatro-types";

export type BalatroSectionState = SlotSectionState<BalatroSection>;

export const useBalatroSection = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean
): BalatroSectionState =>
  useSlotSection(
    widgetId,
    settings,
    type,
    isEditing,
    readSection,
    readBalatroSlot
  );

export type BalatroSlotsInfo = GameSlotsInfo<BalatroSlot>;

export const useBalatroSlots = (): BalatroSlotsInfo | null =>
  useGameSlots("balatro", isBalatroType, readSlots);

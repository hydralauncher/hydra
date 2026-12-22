import type { WidgetSettings } from "../../layout/layout-document";
import { readSlotSection } from "../slot-game/slot-section";
import {
  GAME_SLOTS,
  defaultGameSlot,
  normalizeSlotSettings,
} from "../slot-game/slot-settings";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { isUsableCupheadSlot, readCupheadSlots } from "./cuphead-data";
import {
  isCupheadType,
  type CupheadSection,
  type CupheadSlot,
} from "./cuphead-types";

export const CUPHEAD_SLOTS = GAME_SLOTS;

export const normalizeCupheadSettings = normalizeSlotSettings;

export const defaultCupheadSlot = (
  slots: readonly CupheadSlot[] | null,
  active: number | null
) => defaultGameSlot(slots, active, isUsableCupheadSlot);

export const hasUsableCupheadSlot = (slots: readonly CupheadSlot[] | null) =>
  Boolean(slots?.some(isUsableCupheadSlot));

export const useCupheadSection = (
  widgetId: string,
  settings: WidgetSettings,
  type: string,
  isEditing: boolean
): SlotSectionState<CupheadSection> =>
  useSlotSection(widgetId, settings, type, isEditing, readSlotSection);

export const useCupheadSlots = (): GameSlotsInfo<CupheadSlot> | null =>
  useGameSlots("cuphead", isCupheadType, readCupheadSlots);

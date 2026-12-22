import type { WidgetSettings } from "../../layout/layout-document";
import { readSlotSection } from "../slot-game/slot-section";
import {
  defaultGameSlot,
  normalizeSlotSettings,
} from "../slot-game/slot-settings";
import { useSeedWidget } from "../overview-seed";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { readBossSetting } from "./cuphead-bosses";
import { isUsableCupheadSlot, readCupheadSlots } from "./cuphead-data";
import {
  isCupheadType,
  type CupheadSection,
  type CupheadSlot,
} from "./cuphead-types";

export {
  GAME_SLOTS as CUPHEAD_SLOTS,
  normalizeSlotSettings as normalizeCupheadSettings,
} from "../slot-game/slot-settings";

export const normalizeCupheadBossSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const boss = readBossSetting(settings);
  return {
    ...normalizeSlotSettings(settings),
    ...(boss === null ? {} : { boss }),
  };
};

export function useCupheadDataSettings(
  widgetId: string,
  settings: WidgetSettings
): WidgetSettings {
  const saved = useSeedWidget(widgetId)?.settings.boss;
  const { boss: _boss, ...rest } = settings;
  return saved === undefined ? rest : { ...rest, boss: saved };
}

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
  useSlotSection(
    widgetId,
    useCupheadDataSettings(widgetId, settings),
    type,
    isEditing,
    readSlotSection
  );

export const useCupheadSlots = (): GameSlotsInfo<CupheadSlot> | null =>
  useGameSlots("cuphead", isCupheadType, readCupheadSlots);

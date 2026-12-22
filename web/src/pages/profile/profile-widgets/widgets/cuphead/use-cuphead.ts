import { useContext } from "react";
import { userProfileContext } from "@renderer/context";
import type { WidgetSettings } from "../../layout/layout-document";
import { peekOverview } from "../../layout/overview-api";
import { readSlotSection } from "../slot-game/slot-section";
import { GAME_SLOTS, makeSlotSettings } from "../slot-game/slot-settings";
import { OverviewSeedContext, useSeedWidget } from "../overview-seed";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { readBossSetting } from "./cuphead-bosses";
import {
  isUsableCupheadSlot,
  readAchView,
  readCupheadSlots,
} from "./cuphead-data";
import {
  isCupheadType,
  type CupheadSection,
  type CupheadSlot,
} from "./cuphead-types";

export { GAME_SLOTS as CUPHEAD_SLOTS } from "../slot-game/slot-settings";

const slotSettings = makeSlotSettings(GAME_SLOTS);

export const normalizeCupheadSettings = slotSettings.normalize;

export const readCupheadSlot = slotSettings.read;

export const normalizeCupheadBossSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const boss = readBossSetting(settings);
  return {
    ...normalizeCupheadSettings(settings),
    ...(boss === null ? {} : { boss }),
  };
};

export const normalizeCupheadAchSettings = (
  settings: WidgetSettings
): WidgetSettings =>
  readAchView(settings) === "newest" ? { view: "newest" } : {};

function useCupheadDataSettings(
  widgetId: string,
  settings: WidgetSettings
): WidgetSettings {
  const saved = useSeedWidget(widgetId)?.settings;
  const { boss: _boss, view: _view, ...rest } = settings;
  return {
    ...rest,
    ...(saved?.boss === undefined ? {} : { boss: saved.boss }),
    ...(saved?.view === undefined ? {} : { view: saved.view }),
  };
}

export const defaultCupheadSlot = (
  slots: readonly CupheadSlot[] | null,
  active: number | null
) => slotSettings.defaultSlot(slots, active, isUsableCupheadSlot);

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
    readSlotSection,
    readCupheadSlot
  );

export function useCupheadSettingsSection(
  widgetId: string,
  settings: WidgetSettings,
  type: string
): CupheadSection | null {
  const userId = useContext(userProfileContext).userProfile?.id;
  const { section } = useCupheadSection(widgetId, settings, type, true);
  if (section || !userId) return section;
  const overview = peekOverview(userId);
  const saved = overview?.layout.widgets.find(({ id }) => id === widgetId);
  if (!overview || saved?.type !== type) return null;
  if (readCupheadSlot(saved.settings) !== readCupheadSlot(settings)) {
    return null;
  }
  return readSlotSection(overview.widgets[widgetId]);
}

export function useCupheadAssetsBase(assetsBaseUrl: string | undefined) {
  const userId = useContext(userProfileContext).userProfile?.id;
  const seed = useContext(OverviewSeedContext);
  if (assetsBaseUrl) return assetsBaseUrl;
  const overview =
    (userId ? peekOverview(userId) : null) ?? seed?.overview ?? null;
  if (!overview) return "";
  const bases = overview.layout.widgets
    .filter(({ type }) => isCupheadType(type))
    .map(({ id }) => readSlotSection(overview.widgets[id])?.assetsBaseUrl);
  return bases.find(Boolean) ?? "";
}

export const useCupheadSlots = (): GameSlotsInfo<CupheadSlot> | null =>
  useGameSlots("cuphead", isCupheadType, readCupheadSlots);

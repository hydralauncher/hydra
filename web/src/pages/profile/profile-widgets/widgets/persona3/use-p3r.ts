import type { WidgetSettings } from "../../layout/layout-document";
import { isRecord, readSlotSection } from "../slot-game/slot-section";
import type { SlotSection } from "../slot-game/slot-section";
import { makeSlotSettings } from "../slot-game/slot-settings";
import {
  useGameSlots,
  useSlotSection,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { isP3RType, P3R_STORIES } from "./p3r-types";

export interface P3RStory {
  slot: number;
  hasStats: boolean;
  level: number;
  playtimeSeconds: number;
}

const stories = makeSlotSettings(P3R_STORIES);

export const readP3RStory = stories.read;
export const normalizeP3RSettings = stories.normalize;
export const defaultP3RStory = stories.defaultSlot;

const readStories = (value: unknown): P3RStory[] | null =>
  Array.isArray(value)
    ? value.filter(isRecord).map((item) => ({
        slot: Number(item.slot) || 0,
        hasStats: item.hasStats === true,
        level: Number(item.level) || 0,
        playtimeSeconds: Number(item.playtimeSeconds) || 0,
      }))
    : null;

export const useP3RStories = () =>
  useGameSlots("persona-3-reload", isP3RType, readStories);

export const hasUsableP3RStory = (slots: readonly P3RStory[] | null) =>
  slots?.some((story) => story.hasStats) ?? false;

export const useP3RSection = (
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
    stories.read
  );

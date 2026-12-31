import type { WidgetSettings } from "../../layout/layout-document";
import {
  isRecord,
  readSlotSection,
  type SlotSection,
} from "../slot-game/slot-section";
import { makeSlotSettings } from "../slot-game/slot-settings";
import {
  useGameSlots,
  useSlotSection,
  type GameSlotsInfo,
  type SlotSectionState,
} from "../slot-game/use-slot-section";
import { createGameText } from "../slot-game/game-text";
import { isBmwType, type BmwSlot, type BmwTables } from "./bmw-types";

export const BMW_SLOTS = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] as const;

const slotSettings = makeSlotSettings(BMW_SLOTS);

export const normalizeBmwSettings = slotSettings.normalize;

export const readBmwSlot = slotSettings.read;

export const isUsableBmwSlot = (slot: BmwSlot) => slot.hasStats;

export const defaultBmwSlot = (
  slots: readonly BmwSlot[] | null,
  active: number | null
) => slotSettings.defaultSlot(slots, active, isUsableBmwSlot);

export const hasUsableBmwSlot = (slots: readonly BmwSlot[] | null) =>
  Boolean(slots?.some(isUsableBmwSlot));

const count = (value: unknown) =>
  typeof value === "number" && Number.isFinite(value) ? value : null;

const readBmwSlots = (value: unknown): BmwSlot[] | null =>
  Array.isArray(value)
    ? value.filter(isRecord).flatMap((raw) =>
        typeof raw.slot === "number"
          ? [
              {
                slot: raw.slot,
                hasStats: raw.hasStats === true,
                level: count(raw.level),
                playtimeSeconds: count(raw.playtimeSeconds),
                savedAt: count(raw.savedAt),
              },
            ]
          : []
      )
    : null;

export const useBmwSlots = (): GameSlotsInfo<BmwSlot> | null =>
  useGameSlots("black-myth-wukong", isBmwType, readBmwSlots);

export const useBmwSection = (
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
    readBmwSlot
  );

const EMPTY_TABLES = {
  items: {},
  w: {},
  trees: [],
  ach: [],
} as unknown as BmwTables;

const isTables = (value: unknown): value is BmwTables =>
  isRecord(value) &&
  [
    value.items,
    value.w,
    value.suits,
    value.tal,
    value.relics,
    value.chap,
    value.shr,
    value.med,
    value.twin,
    value.hub,
  ].every(isRecord) &&
  [value.trees, value.ach, value.seen, value.medo, value.spo].every(
    Array.isArray
  ) &&
  isRecord(value.tx) &&
  [value.tx.t, value.tx.s, value.tx.cd, value.tx.w].every(isRecord);

export const useBmwTables = createGameText(EMPTY_TABLES, isTables);

export const hasTables = (tables: BmwTables) => tables.trees.length > 0;

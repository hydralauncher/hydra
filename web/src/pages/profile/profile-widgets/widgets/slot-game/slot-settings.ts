import type { WidgetSettings } from "../../layout/layout-document";

export const GAME_SLOTS = [1, 2, 3] as const;

const isGameSlot = (value: unknown): value is number =>
  typeof value === "number" &&
  (GAME_SLOTS as readonly number[]).includes(value);

export const readSlotSetting = (settings: WidgetSettings): number | null =>
  isGameSlot(settings.slot) ? settings.slot : null;

export const defaultGameSlot = <T extends { slot: number }>(
  slots: readonly T[] | null,
  active: number | null,
  usable: (slot: T) => boolean
): number => {
  const activeInfo = slots?.find((slot) => slot.slot === active);
  if (active !== null && activeInfo && usable(activeInfo)) return active;
  const firstUsable = slots?.find(usable);
  if (firstUsable) return firstUsable.slot;
  if (isGameSlot(active)) return active;
  return GAME_SLOTS[0];
};

export const normalizeSlotSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const slot = readSlotSetting(settings);
  return slot === null ? {} : { slot };
};

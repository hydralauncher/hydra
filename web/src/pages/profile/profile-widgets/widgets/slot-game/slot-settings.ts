import type { WidgetSettings } from "../../layout/layout-document";

export const GAME_SLOTS = [1, 2, 3] as const;

const isSlotNumber = (value: unknown): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= 1;

export const readSlotSetting = (settings: WidgetSettings): number | null =>
  isSlotNumber(settings.slot) ? settings.slot : null;

export const normalizeSlotSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const slot = readSlotSetting(settings);
  return slot === null ? {} : { slot };
};

export const makeSlotSettings = (allowed: readonly number[]) => {
  const read = (settings: WidgetSettings): number | null => {
    const slot = readSlotSetting(settings);
    return slot !== null && allowed.includes(slot) ? slot : null;
  };

  const normalize = (settings: WidgetSettings): WidgetSettings => {
    const slot = read(settings);
    return slot === null ? {} : { slot };
  };

  const defaultSlot = <T extends { slot: number }>(
    slots: readonly T[] | null,
    active: number | null,
    usable: (slot: T) => boolean
  ): number => {
    const choices = slots?.filter(({ slot }) => allowed.includes(slot)) ?? [];
    const activeInfo = choices.find(({ slot }) => slot === active);
    if (activeInfo && usable(activeInfo)) return activeInfo.slot;
    const firstUsable = choices.find(usable);
    if (firstUsable) return firstUsable.slot;
    if (active !== null && allowed.includes(active)) return active;
    return allowed[0] ?? 1;
  };

  return { read, normalize, defaultSlot };
};

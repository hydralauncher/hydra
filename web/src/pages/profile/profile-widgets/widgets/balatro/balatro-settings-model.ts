import type { WidgetSettings } from "../../layout/layout-document";
import { isUsableSlot } from "./balatro-data";
import type { BalatroSlot } from "./balatro-types";

export const BALATRO_SLOTS = [1, 2, 3] as const;

export const readBalatroSlot = (settings: WidgetSettings): number | null => {
  const value = settings.slot;
  return typeof value === "number" &&
    (BALATRO_SLOTS as readonly number[]).includes(value)
    ? value
    : null;
};

export const defaultBalatroSlot = (
  slots: readonly BalatroSlot[] | null,
  active: number | null
): number => {
  const activeInfo = slots?.find((slot) => slot.slot === active);
  if (active !== null && activeInfo && isUsableSlot(activeInfo)) return active;
  const firstUsable = slots?.find(isUsableSlot);
  if (firstUsable) return firstUsable.slot;
  if (
    active !== null &&
    (BALATRO_SLOTS as readonly number[]).includes(active)
  ) {
    return active;
  }
  return BALATRO_SLOTS[0];
};

export const hasUsableBalatroSlot = (slots: readonly BalatroSlot[] | null) =>
  Boolean(slots?.some(isUsableSlot));

export const normalizeBalatroSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const slot = readBalatroSlot(settings);
  return slot === null ? {} : { slot };
};

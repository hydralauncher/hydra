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
  slots: readonly BalatroSlot[] | null
): number | null => slots?.find(isUsableSlot)?.slot ?? null;

export const hasUsableBalatroSlot = (slots: readonly BalatroSlot[] | null) =>
  Boolean(slots?.some(isUsableSlot));

export const normalizeBalatroSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const slot = readBalatroSlot(settings);
  return slot === null ? {} : { slot };
};

import type { WidgetSettings } from "../../layout/layout-document";
import { isRe4Slot, RE4_STAGES } from "./re4-data";
import type { Re4Stage } from "./re4-types";

export type Re4Screen = "load" | "save";
export type Re4Background = "scene" | "stage";

export const readRe4Slot = (settings: WidgetSettings): number | null =>
  isRe4Slot(settings.slot) ? settings.slot : null;

export const readRe4Stage = (settings: WidgetSettings): Re4Stage | null =>
  RE4_STAGES.find((stage) => stage === settings.stage) ?? null;

export const readRe4Names = (settings: WidgetSettings) =>
  settings.names === true;

export const readRe4Background = (settings: WidgetSettings): Re4Background =>
  settings.background === "stage" ? "stage" : "scene";

export const readRe4Screen = (settings: WidgetSettings): Re4Screen =>
  settings.screen === "save" ? "save" : "load";

export const normalizeRe4SlotSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const slot = readRe4Slot(settings);
  return slot === null ? {} : { slot };
};

export const normalizeRe4MercSettings = (
  settings: WidgetSettings
): WidgetSettings => {
  const stage = readRe4Stage(settings);
  return {
    ...(stage ? { stage } : {}),
    ...(readRe4Background(settings) === "stage" ? { background: "stage" } : {}),
    names: readRe4Names(settings),
  };
};

export const normalizeRe4TypeSettings = (
  settings: WidgetSettings
): WidgetSettings => ({ screen: readRe4Screen(settings) });

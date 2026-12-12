import type { ButtonName, InputName, ScreenName } from "./names";

/** Counts since the last summary. The counts of two tabs add up. */
export interface UiSummary {
  screens: Partial<Record<ScreenName, number>>;
  screen_seconds: Partial<Record<ScreenName, number>>;
  clicks: Partial<Record<`${ScreenName}:${ButtonName}`, number>>;
  input: Record<InputName, number>;
  duration_s: number;
}

/**
 * The desktop app's analytics events that exist in a browser. Every property is
 * a number or a name from names.ts: no event can carry text.
 */
export interface AnalyticsEvents {
  app_start: { start_ms: number };
  ui_summary: UiSummary;
  sign_in: undefined;
  sign_out: undefined;
  checkout_open: undefined;
  /** Only for the `detailPercent` share. */
  $screen: { $screen_name: ScreenName };
  /** Only for the `detailPercent` share. */
  ui_click: { screen: ScreenName; button: ButtonName; input: InputName };
}

export type AnalyticsEvent = keyof AnalyticsEvents;

export const emptySummary = (): UiSummary => ({
  screens: {},
  screen_seconds: {},
  clicks: {},
  input: { mouse: 0, keyboard: 0, controller: 0 },
  duration_s: 0,
});

type Counts = Partial<Record<string, number>>;

export const add = (counts: Counts, name: string, amount: number) => {
  counts[name] = (counts[name] ?? 0) + amount;
};

const addAll = (into: Counts, from: Counts) => {
  for (const [name, amount] of Object.entries(from)) {
    if (amount) add(into, name, amount);
  }
};

export const addSummary = (into: UiSummary, from: UiSummary) => {
  addAll(into.screens, from.screens);
  addAll(into.screen_seconds, from.screen_seconds);
  addAll(into.clicks, from.clicks);
  addAll(into.input, from.input);
  into.duration_s += from.duration_s;
};

export const isEmptySummary = (summary: UiSummary) =>
  Object.keys(summary.screens).length === 0 &&
  Object.keys(summary.clicks).length === 0 &&
  summary.duration_s < 1;

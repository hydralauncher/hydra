import type { AnalyticsHandoff } from "@types";

import {
  appendAnalyticsHandoffParams,
  isAnalyticsId,
} from "../../shared/analytics-handoff.js";

// The launcher's PostHog id lives in the renderer (src/renderer/src/analytics.ts),
// which reports it here for the auth window's and the checkout's addresses.
let currentHandoff: AnalyticsHandoff | null = null;

/** The handoff when `value` is one, else null. */
export const parseAnalyticsHandoff = (
  value: unknown
): AnalyticsHandoff | null => {
  if (!value || typeof value !== "object") return null;

  const { distinctId, isIdentified } = value as Record<string, unknown>;
  if (!isAnalyticsId(distinctId)) return null;

  return { distinctId, isIdentified: isIdentified === true };
};

/** What the renderer last reported; null when analytics is off. */
export const setAnalyticsHandoff = (value: unknown) => {
  currentHandoff = parseAnalyticsHandoff(value);
};

/** Adds the handoff to a Hydra page's query. Does nothing without one. */
export const appendAnalyticsHandoff = (
  searchParams: URLSearchParams,
  handoff: AnalyticsHandoff | null = currentHandoff
) => appendAnalyticsHandoffParams(searchParams, handoff);

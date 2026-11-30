import type { AnalyticsHandoff } from "@types";

// The launcher's PostHog id lives in the renderer (src/renderer/src/analytics.ts),
// which reports it here. Auth and checkout read it from their address under
// these names (hydra-web apps/ui/src/analytics.ts), so the user is the same
// person in PostHog there as in the launcher.
const HANDOFF_ID_PARAM = "ph_device_id";
/** `1` when the id is an identified user's, left out when anonymous. */
const HANDOFF_IDENTIFIED_PARAM = "ph_identified";
// An anonymous id is a UUID and a user id a hashid: anything else (an email,
// above all) is not passed on.
const ID_PATTERN = /^[A-Za-z0-9_-]{1,200}$/;

let currentHandoff: AnalyticsHandoff | null = null;

/** The handoff when `value` is one, else null. */
export const parseAnalyticsHandoff = (
  value: unknown
): AnalyticsHandoff | null => {
  if (!value || typeof value !== "object") return null;

  const { distinctId, isIdentified } = value as Record<string, unknown>;
  if (typeof distinctId !== "string" || !ID_PATTERN.test(distinctId)) {
    return null;
  }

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
) => {
  if (!handoff) return;

  searchParams.set(HANDOFF_ID_PARAM, handoff.distinctId);
  if (handoff.isIdentified) searchParams.set(HANDOFF_IDENTIFIED_PARAM, "1");
};

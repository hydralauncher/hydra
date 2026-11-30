import type { AnalyticsHandoff } from "@types";

// The launcher hands its PostHog id to the Hydra pages it opens (auth,
// checkout, the Hydra Cloud paywall), which read it from their address under
// these names (hydra-web apps/ui/src/analytics.ts), so the user is the same
// person in PostHog there as in the launcher. The main process and the
// renderer both build those addresses: what they agree on lives here.
export const ANALYTICS_HANDOFF_ID_PARAM = "ph_device_id";
/** `1` when the id is an identified user's, left out when anonymous. */
export const ANALYTICS_HANDOFF_IDENTIFIED_PARAM = "ph_identified";

/** The longest PostHog id that is handed off or identified with. */
export const ANALYTICS_ID_MAX_LENGTH = 200;

const ANALYTICS_ID_CHARACTERS = /^[A-Za-z0-9_-]+$/;

/**
 * An anonymous id is a UUID and a user id a hashid: anything else (an email,
 * above all) is not one.
 */
export const isAnalyticsId = (value: unknown): value is string =>
  typeof value === "string" &&
  value.length <= ANALYTICS_ID_MAX_LENGTH &&
  ANALYTICS_ID_CHARACTERS.test(value);

/** Adds the handoff to a Hydra page's query. Does nothing without one. */
export const appendAnalyticsHandoffParams = (
  searchParams: URLSearchParams,
  handoff: AnalyticsHandoff | null
) => {
  if (!handoff) return;

  searchParams.set(ANALYTICS_HANDOFF_ID_PARAM, handoff.distinctId);
  if (handoff.isIdentified) {
    searchParams.set(ANALYTICS_HANDOFF_IDENTIFIED_PARAM, "1");
  }
};

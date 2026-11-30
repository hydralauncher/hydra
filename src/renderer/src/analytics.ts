import type { PostHog } from "posthog-js";
import type { AnalyticsHandoff } from "@types";

/**
 * Product analytics for the launcher, sent to Hydra's self-hosted PostHog, in
 * the same project as hydralauncher.gg, auth and checkout (hydra-web
 * apps/ui/src/analytics.ts, hydra-site Base.astro).
 *
 * The launcher only says who the user is: it identifies them by their public
 * user id and hands its PostHog id to auth and checkout when it opens them,
 * so one person is the same person in all four. It captures nothing by
 * itself (no pageviews, clicks, recordings or heatmaps).
 *
 * Without a token, in development, in staging builds and outside the packaged
 * app nothing loads and every call here does nothing. Analytics never gets in
 * the way: failures are swallowed.
 */
const POSTHOG_HOST = "https://posthog.hydralauncher.gg";

// The names auth, checkout and hydralauncher.gg read the handoff from.
const HANDOFF_ID_PARAM = "ph_device_id";
/** `1` when the id is an identified user's, left out when anonymous. */
const HANDOFF_IDENTIFIED_PARAM = "ph_identified";
// An anonymous id is a UUID and a user id a hashid: anything else (an email,
// above all) is not used.
const ID_PATTERN = /^[A-Za-z0-9_-]{1,200}$/;

// Loaded by initAnalytics, and only when analytics is on.
let posthog: PostHog | null = null;

const currentHandoff = (): AnalyticsHandoff | null => {
  if (!posthog) return null;

  const distinctId = posthog.get_distinct_id();
  if (!ID_PATTERN.test(distinctId)) return null;

  return { distinctId, isIdentified: posthog._isIdentified() };
};

/**
 * Tells the main process who this is in PostHog: it builds the auth window's
 * and the checkout's addresses (open-auth-window.ts, open-checkout.ts).
 */
const publishHandoff = () => {
  try {
    // An installed app can be older than the renderer it loads.
    void globalThis.window.electron.setAnalyticsHandoff?.(currentHandoff());
  } catch {
    // Analytics never gets in the way.
  }
};

export async function initAnalytics() {
  const token = import.meta.env.RENDERER_VITE_POSTHOG_TOKEN;

  if (posthog || !token || !import.meta.env.PROD) return;

  try {
    // Missing in a browser (the renderer is also served from the web) and in
    // apps older than this code: neither sends anything.
    const bridge = globalThis.window.electron;
    if (typeof bridge?.isPackaged !== "function") return;

    const [isPackaged, isStaging] = await Promise.all([
      bridge.isPackaged(),
      bridge.isStaging(),
    ]);
    if (!isPackaged || isStaging) return;

    const { default: client } = await import("posthog-js");

    client.init(token, {
      api_host: POSTHOG_HOST,
      person_profiles: "identified_only",
      // Not shared across subdomains: auth is still on another site, so the
      // handoff is what carries the user over.
      persistence: "localStorage+cookie",
      autocapture: false,
      rageclick: false,
      capture_pageview: false,
      capture_pageleave: false,
      capture_dead_clicks: false,
      capture_performance: false,
      capture_exceptions: false,
      enable_heatmaps: false,
      disable_session_recording: true,
      disable_surveys: true,
      advanced_disable_flags: true,
      // Nothing above needs PostHog's extra scripts, and the page's content
      // security policy would not let them load.
      disable_external_dependency_loading: true,
    });
    client.register({ app: "launcher" });

    posthog = client;
    publishHandoff();
  } catch {
    posthog = null;
  }
}

/**
 * Links this install's events, before and after, to the user. `userId` is the
 * public user id (the hashid the API uses), shared by every Hydra product;
 * never an email.
 */
export function identifyUser(userId: string) {
  if (!posthog || !ID_PATTERN.test(userId)) return;

  try {
    if (posthog.get_distinct_id() !== userId) posthog.identify(userId);
    publishHandoff();
  } catch {
    // Analytics never gets in the way.
  }
}

/** After sign-out: what comes next belongs to a new anonymous visitor. */
export function resetAnalytics() {
  if (!posthog) return;

  try {
    // Signed-out users are cleared on every start: only a user is forgotten.
    if (posthog._isIdentified()) posthog.reset();
    publishHandoff();
  } catch {
    // Analytics never gets in the way.
  }
}

/**
 * The URL with this user's PostHog id, for a Hydra page the renderer loads by
 * itself (the Hydra Cloud paywall is checkout in an iframe).
 */
export function withAnalyticsHandoff(value: string): string {
  try {
    const handoff = currentHandoff();
    if (!handoff) return value;

    const url = new URL(value);
    url.searchParams.set(HANDOFF_ID_PARAM, handoff.distinctId);
    if (handoff.isIdentified) {
      url.searchParams.set(HANDOFF_IDENTIFIED_PARAM, "1");
    }

    return url.toString();
  } catch {
    return value;
  }
}

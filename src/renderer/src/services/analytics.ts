import posthog, { type CaptureResult } from "posthog-js";
import { sampleByDistinctId } from "posthog-js/customizations";
// Bundles the session recorder: disable_external_dependency_loading keeps the
// SDK from fetching it.
import "posthog-js/dist/lazy-recorder";

// The project token is public: the website sends with the same one.
const POSTHOG_HOST = "https://posthog.hydralauncher.gg";
const POSTHOG_TOKEN = "phc_A8PFzdYNeunEyx8y66GeL59aakkWWPvGGqmM7R5rJBuL"; // NOSONAR - public project key

// Share of installs that send analytics. An install sends all of its events or
// none. Start small and raise this once the event volume is known.
const ANALYTICS_SAMPLE_RATE = 0.1;
const analyticsSample = sampleByDistinctId(ANALYTICS_SAMPLE_RATE);

// PostHog draws launcher heatmaps over session replays, because its screenshot
// service cannot render the launcher without the Electron bridge. Record this
// share of launches from installs that send analytics, for a few minutes each.
const RECORDING_SAMPLE_RATE = 0.01;
const RECORDING_MAX_DURATION_MS = 5 * 60 * 1000;

// Recordings mask typed input by default. Settings pages and dialogs also show
// the account email and local file paths as text, so mask all text inside them.
const RECORDING_MASKED_TEXT_SELECTOR = [
  ".settings__container",
  ".settings-page",
  ".modal",
  ".file-explorer-modal",
].join(", ");

// These routes open their own BrowserWindow (notification overlays, chat,
// sign-in). Only the main window and Big Picture send analytics.
const SECONDARY_WINDOW_ROUTES = [
  "/achievement-notification",
  "/game-launcher",
  "/friends-window",
  "/chat-window",
  "/auth-window",
  "/retroachievements-connection",
  "/theme-editor",
];

export const initAnalytics = async (isStaging: boolean) => {
  if (import.meta.env.DEV || isStaging) return;

  // Remote windows load "#/auth-window", local fallbacks load "#auth-window".
  const route = "/" + globalThis.location.hash.replace(/^#\/?/, "");
  if (SECONDARY_WINDOW_ROUTES.some((path) => route.startsWith(path))) return;

  posthog.init(POSTHOG_TOKEN, {
    api_host: POSTHOG_HOST,
    defaults: "2026-01-30",
    person_profiles: "identified_only",
    // The HashRouter keeps the path at "/", so PostHog's own pageview capture
    // never sees a route change. AnalyticsPageviews sends them instead.
    capture_pageview: false,
    capture_pageleave: true,
    autocapture: true,
    enable_heatmaps: true,
    capture_dead_clicks: false,
    capture_performance: false,
    capture_exceptions: false,
    disable_session_recording: true,
    session_recording: {
      maskAllInputs: true,
      maskTextSelector: RECORDING_MASKED_TEXT_SELECTOR,
    },
    disable_surveys: true,
    // Everything above runs from the bundled SDK. The renderer's CSP allows
    // scripts only from known hosts, so never load SDK extensions remotely.
    disable_external_dependency_loading: true,
    before_send: analyticsSample,
  });

  posthog.register({
    app_version: await globalThis.electron.getVersion(),
    window: route.startsWith("/big-picture") ? "big-picture" : "main",
  });

  // Ask the sampling hook about this install with a stand-in event.
  const sampleCheck: CaptureResult = {
    uuid: "",
    event: "sample_check",
    properties: { distinct_id: posthog.get_distinct_id() },
  };
  const sendsAnalytics = analyticsSample(sampleCheck) !== null;

  // Math.random only picks which launches record; nothing depends on it.
  const recordsLaunch = Math.random() < RECORDING_SAMPLE_RATE; // NOSONAR

  if (sendsAnalytics && recordsLaunch) {
    // The launch was already sampled here, so skip PostHog's own controls.
    posthog.startSessionRecording(true);
    setTimeout(() => posthog.stopSessionRecording(), RECORDING_MAX_DURATION_MS);
  }
};

// Sends a pageview for a route of the HashRouter. $pathname carries the route,
// so PostHog's web analytics lists pages instead of "/" for every view.
export const trackPageview = (pathname: string) => {
  if (!posthog.__loaded) return;
  posthog.capture("$pageview", { $pathname: pathname });
};

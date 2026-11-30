import { useSyncExternalStore } from "react";
import i18n from "i18next";
import type { PostHog } from "posthog-js";
import type { AnalyticsHandoff } from "@types";
import {
  appendAnalyticsHandoffParams,
  isAnalyticsId,
  toAnalyticsLocale,
} from "@shared";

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
 * Whatever is sent carries the properties every Hydra product sends: `app`,
 * `environment`, `platform`, `locale` and `app_version`.
 *
 * Without a token, in development, in staging builds and outside the packaged
 * app nothing loads and every call here does nothing. Analytics never gets in
 * the way: the page does not wait for it and failures are swallowed.
 */
const POSTHOG_HOST = "https://posthog.hydralauncher.gg";

// Loaded by initAnalytics, and only when analytics is on.
let posthog: PostHog | null = null;
let hasInitStarted = false;

// The installed app's version, known once PostHog is loaded.
let installedAppVersion: string | null = null;

// Who the app last said the user is: a user id, null once signed out, and
// undefined until it says. PostHog loads after the page, so this is kept and
// applied when it is ready.
let requestedUserId: string | null | undefined;

// What the main process and the paywall were last told. Only replaced when it
// changes, so it can be compared by reference.
let publishedHandoff: AnalyticsHandoff | null = null;
const handoffListeners = new Set<() => void>();

const readHandoff = (): AnalyticsHandoff | null => {
  if (!posthog) return null;

  const distinctId = posthog.get_distinct_id();
  if (!isAnalyticsId(distinctId)) return null;

  return { distinctId, isIdentified: posthog._isIdentified() };
};

const isSameHandoff = (
  first: AnalyticsHandoff | null,
  second: AnalyticsHandoff | null
) =>
  first?.distinctId === second?.distinctId &&
  first?.isIdentified === second?.isIdentified;

/**
 * Tells everyone who this is in PostHog: the main process, which builds the
 * auth window's and the checkout's addresses (open-auth-window.ts,
 * open-checkout.ts), and the pages the renderer loads by itself
 * (useAnalyticsHandoff).
 */
const publishHandoff = () => {
  try {
    const handoff = readHandoff();
    // An installed app can be older than the renderer it loads.
    void globalThis.window.electron.setAnalyticsHandoff?.(handoff);

    if (isSameHandoff(publishedHandoff, handoff)) return;

    publishedHandoff = handoff;
    for (const listener of handoffListeners) listener();
  } catch {
    // Analytics never gets in the way.
  }
};

// The language the app is shown in, as the other products send it.
const readLocale = () =>
  toAnalyticsLocale(i18n.resolvedLanguage ?? i18n.language);

/**
 * What every Hydra product sends with everything. Registered before anything
 * is sent, and again after a sign-out, which forgets it along with the user.
 */
const registerStandardProperties = () => {
  if (!posthog || !installedAppVersion) return;

  posthog.register({
    app: "launcher",
    // Nothing loads outside a packaged production build (see initAnalytics),
    // so this is the only environment the launcher ever sends.
    environment: "production",
    platform: "electron",
    locale: readLocale(),
    app_version: installedAppVersion,
  });
};

/** Keeps `locale` the language in use, for whatever is sent from now on. */
const registerLocale = () => {
  try {
    posthog?.register({ locale: readLocale() });
  } catch {
    // Analytics never gets in the way.
  }
};

/** Makes PostHog's user the one last asked for, once PostHog is there. */
const applyRequestedIdentity = () => {
  if (!posthog) return;

  try {
    if (requestedUserId) {
      if (posthog.get_distinct_id() !== requestedUserId) {
        posthog.identify(requestedUserId);
      }
    } else if (requestedUserId === null && posthog._isIdentified()) {
      // Signed-out users are cleared on every start: only a user is forgotten.
      posthog.reset();
      registerStandardProperties();
    }
  } catch {
    // Analytics never gets in the way.
  }

  publishHandoff();
};

/**
 * Loads PostHog. Not to be awaited before rendering: installed apps load the
 * renderer remotely, and the launcher must not wait for an optional chunk.
 * Whoever identifyUser and resetAnalytics name in the meantime is applied
 * once it is loaded.
 */
export async function initAnalytics() {
  const token = import.meta.env.RENDERER_VITE_POSTHOG_TOKEN;

  if (hasInitStarted || !token || !import.meta.env.PROD) return;
  hasInitStarted = true;

  try {
    // Missing in a browser (the renderer is also served from the web) and in
    // apps older than this code: neither sends anything.
    const bridge = globalThis.window.electron;
    if (typeof bridge?.isPackaged !== "function") return;

    const [isPackaged, isStaging, appVersion] = await Promise.all([
      bridge.isPackaged(),
      bridge.isStaging(),
      // The installed app's version, not the renderer's: installed apps load
      // the renderer remotely, and the two can differ.
      bridge.getVersion(),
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
    posthog = client;
    installedAppVersion = appVersion;
    // Before anything is sent, so identifying the user carries them too.
    registerStandardProperties();
    // Also fires when i18n finishes starting, should PostHog load first.
    i18n.on("languageChanged", registerLocale);
    applyRequestedIdentity();
  } catch {
    posthog = null;
    installedAppVersion = null;
  }
}

/**
 * Links this install's events, before and after, to the user. `userId` is the
 * public user id (the hashid the API uses), shared by every Hydra product;
 * never an email.
 */
export function identifyUser(userId: string) {
  if (!isAnalyticsId(userId)) return;

  requestedUserId = userId;
  applyRequestedIdentity();
}

/** After sign-out: what comes next belongs to a new anonymous visitor. */
export function resetAnalytics() {
  requestedUserId = null;
  applyRequestedIdentity();
}

const subscribeToHandoff = (listener: () => void) => {
  handoffListeners.add(listener);
  return () => {
    handoffListeners.delete(listener);
  };
};

const getPublishedHandoff = () => publishedHandoff;

/**
 * Who this is in PostHog right now, null when analytics is off or not loaded
 * yet. Changes when the user signs in, out or switches account, so a page
 * that carries the handoff in its address can be loaded again.
 */
export function useAnalyticsHandoff(): AnalyticsHandoff | null {
  return useSyncExternalStore(subscribeToHandoff, getPublishedHandoff);
}

/**
 * The URL with this user's PostHog id, for a Hydra page the renderer loads by
 * itself (the Hydra Cloud paywall is checkout in an iframe).
 */
export function withAnalyticsHandoff(
  value: string,
  handoff: AnalyticsHandoff | null = publishedHandoff
): string {
  if (!handoff) return value;

  try {
    const url = new URL(value);
    appendAnalyticsHandoffParams(url.searchParams, handoff);

    return url.toString();
  } catch {
    return value;
  }
}

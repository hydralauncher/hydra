const trimSlash = (value: string) => value.replace(/\/+$/, "");

export const env = {
  apiUrl: trimSlash(import.meta.env.VITE_API_URL || "/api"),
  // Where the dev server sends "/api" (vite.config.ts); empty in builds.
  devApiTarget: import.meta.env.VITE_DEV_API_TARGET || "",
  authUrl: trimSlash(
    import.meta.env.VITE_AUTH_URL || "https://auth.hydralauncher.gg"
  ),
  checkoutUrl: trimSlash(
    import.meta.env.VITE_CHECKOUT_URL || "https://checkout.hydralauncher.gg"
  ),
  sentryDsn: import.meta.env.VITE_SENTRY_DSN || "",
  // Analytics (src/services/analytics): set in production builds only.
  posthogToken: import.meta.env.VITE_POSTHOG_TOKEN || "",
  analyticsConfigUrl: import.meta.env.VITE_ANALYTICS_CONFIG_URL || "",
  // The commit: production deploys several builds of one version.
  build: (import.meta.env.VITE_BUILD_COMMIT || "").slice(0, 9),
  version: import.meta.env.VITE_APP_VERSION || "0.1.0",
};

// Staging builds point Hydra Auth at a host named "staging". The API URL is
// "/api" behind the dev proxy, so it can't tell.
export const isStaging =
  env.authUrl.includes("staging") || env.apiUrl.includes("staging");

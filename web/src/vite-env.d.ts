/// <reference types="vite/client" />
/// <reference types="vite-plugin-svgr/client" />

interface ImportMetaEnv {
  readonly RENDERER_VITE_EXTERNAL_RESOURCES_URL: string;
  readonly RENDERER_VITE_SENTRY_DSN: string;
  readonly VITE_DEV_API_TARGET?: string;
  readonly VITE_POSTHOG_TOKEN?: string;
  readonly VITE_BUILD_COMMIT?: string;
  readonly VITE_ANALYTICS_CONFIG_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

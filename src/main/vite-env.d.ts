/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly MAIN_VITE_STEAMGRIDDB_API_KEY: string;
  readonly MAIN_VITE_sourceSix_USERNAME: string;
  readonly MAIN_VITE_sourceSix_PASSWORD: string;
  readonly MAIN_VITE_SENTRY_DSN: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

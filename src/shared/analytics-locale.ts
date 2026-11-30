/** What is sent when the app's language is not known. */
export const ANALYTICS_FALLBACK_LOCALE = "en";

const LANGUAGE_BASE = /^[a-z]{2,3}$/;

/**
 * The `locale` every Hydra product sends to PostHog: the language without its
 * region (`pt-BR` and `pt-PT` are both `pt`), as hydralauncher.gg, auth and
 * checkout send it, so one language is one value in all of them.
 */
export const toAnalyticsLocale = (language: unknown): string => {
  if (typeof language !== "string") return ANALYTICS_FALLBACK_LOCALE;

  const [base] = language.trim().toLowerCase().split(/[-_]/);

  return LANGUAGE_BASE.test(base) ? base : ANALYTICS_FALLBACK_LOCALE;
};

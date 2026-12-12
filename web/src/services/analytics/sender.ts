import { env } from "@renderer/platform/env";

/** Hydra's self-hosted PostHog. */
const BATCH_URL = "https://posthog.hydralauncher.gg/batch/";

export interface BatchEvent {
  event: string;
  distinct_id: string;
  timestamp: string;
  uuid: string;
  properties: Record<string, unknown>;
}

/**
 * Posts to PostHog's batch endpoint. posthog-js would do the same for 57 KB
 * (gzip) and adds the page's address, which holds game and user ids, to every
 * event. A string body is text/plain, so there is no CORS preflight, and
 * `keepalive` lets the request finish after the page is gone (where the browser
 * has it: `sendBeacon` would send cookies).
 */
export const sendBatch = (batch: BatchEvent[]) => {
  const body = JSON.stringify({
    api_key: env.posthogToken,
    sent_at: new Date().toISOString(),
    batch,
  });

  fetch(BATCH_URL, {
    method: "POST",
    body,
    keepalive: true,
    credentials: "omit",
    referrerPolicy: "no-referrer",
  }).catch(() => undefined);
};

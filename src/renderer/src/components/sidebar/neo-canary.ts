// The Neo canary: a PostHog experiment decides which signed-in users see the
// sidebar card that offers the Hydra Neo installer.
//
// Only the experiment talks to PostHog. It asks for this one flag and sends
// the `$feature_flag_called` exposure that PostHog experiments count, once per
// user and variant. Nothing else is sent: no pageviews, no autocapture, no
// person profiles.

const POSTHOG_HOST = "https://posthog.hydralauncher.gg";
// The project's public token, the same one hydralauncher.gg and Neo send with.
// PostHog project tokens can only send events and read flags.
const POSTHOG_TOKEN = "phc_trBNMZiEYJcfkYmjZC3kYGpbzZTeEbkS9Pk5JkS2wV4f";

export const NEO_CANARY_FLAG = "neo-canary";
// The variant that shows the card. The experiment's other variant is "control".
export const NEO_CANARY_VARIANT = "test";

const FLAG_CACHE_MS = 12 * 60 * 60 * 1000;
const REQUEST_TIMEOUT_MS = 10_000;
// PostHog's own rule for usable distinct ids, as Neo applies it.
const DISTINCT_ID = /^[A-Za-z0-9_-]{1,200}$/;

// QA: set to "test" or "control" to skip PostHog for this machine.
const FORCE_KEY = "neo-canary:force";
const flagKey = (userId: string) => `neo-canary:flag:${userId}`;
const exposureKey = (userId: string) => `neo-canary:exposure:${userId}`;

export type NeoCanaryVariant = string | boolean | null;

interface CachedFlag {
  variant: NeoCanaryVariant;
  at: number;
}

interface FlagsResponse {
  errorsWhileComputingFlags?: boolean;
  flags?: Record<string, { enabled?: boolean; variant?: string | null }>;
}

const readStorage = (key: string) => {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
};

const writeStorage = (key: string, value: string) => {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Storage is full or blocked: the next start asks again.
  }
};

const readCachedFlag = (userId: string): NeoCanaryVariant | undefined => {
  try {
    const cached = JSON.parse(
      readStorage(flagKey(userId)) ?? "null"
    ) as CachedFlag | null;
    if (!cached || typeof cached.at !== "number") return undefined;
    if (Date.now() - cached.at > FLAG_CACHE_MS) return undefined;
    return cached.variant;
  } catch {
    return undefined;
  }
};

const post = async <T>(path: string, body: unknown): Promise<T> => {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);

  try {
    const response = await fetch(`${POSTHOG_HOST}${path}`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
      credentials: "omit",
      signal: controller.signal,
    });
    if (!response.ok) throw new Error(`PostHog answered ${response.status}`);
    return (await response.json()) as T;
  } finally {
    clearTimeout(timeout);
  }
};

export const isUsableDistinctId = (userId: string) =>
  DISTINCT_ID.test(userId) && !userId.includes("@");

/** The user's variant of the Neo canary experiment, cached for 12 hours. */
export const getNeoCanaryVariant = async (
  userId: string
): Promise<NeoCanaryVariant> => {
  const forced = readStorage(FORCE_KEY);
  if (forced) return forced;

  if (!isUsableDistinctId(userId)) return null;

  const cached = readCachedFlag(userId);
  if (cached !== undefined) return cached;

  const answer = await post<FlagsResponse>("/flags/?v=2", {
    api_key: POSTHOG_TOKEN,
    distinct_id: userId,
    flag_keys_to_evaluate: [NEO_CANARY_FLAG],
  });

  const flag = answer.flags?.[NEO_CANARY_FLAG];
  // A flag that failed to compute is not an answer: ask again next start.
  if (!flag && answer.errorsWhileComputingFlags) return null;

  const variant: NeoCanaryVariant = flag
    ? (flag.variant ?? flag.enabled ?? null)
    : null;
  writeStorage(flagKey(userId), JSON.stringify({ variant, at: Date.now() }));
  return variant;
};

/**
 * Tells PostHog the user was enrolled in the experiment, for control and test
 * alike, once per user and variant.
 */
export const reportNeoCanaryExposure = async (
  userId: string,
  variant: NeoCanaryVariant
) => {
  if (variant === null || variant === false) return;
  if (readStorage(FORCE_KEY) || !isUsableDistinctId(userId)) return;

  const sent = String(variant);
  if (readStorage(exposureKey(userId)) === sent) return;

  await post("/i/v0/e/", {
    api_key: POSTHOG_TOKEN,
    event: "$feature_flag_called",
    distinct_id: userId,
    timestamp: new Date().toISOString(),
    properties: {
      $feature_flag: NEO_CANARY_FLAG,
      $feature_flag_response: variant,
      $process_person_profile: false,
      $lib: "hydra-launcher",
    },
  });
  writeStorage(exposureKey(userId), sent);
};

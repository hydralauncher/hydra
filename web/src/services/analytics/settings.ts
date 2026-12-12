import { env } from "@renderer/platform/env";

/** The shares of the browsers that send, from 0 to 100. */
export interface Sampling {
  usage: number;
  errors: number;
  detail: number;
  /** The signed-in account is on the list of accounts to look at. */
  isListed: boolean;
}

export const NOBODY: Sampling = {
  usage: 0,
  errors: 0,
  detail: 0,
  isListed: false,
};
const MAX_PERCENT = 100;

export const EVERYBODY: Sampling = {
  usage: MAX_PERCENT,
  errors: MAX_PERCENT,
  detail: MAX_PERCENT,
  isListed: false,
};

const isPercent = (value: unknown): value is number =>
  typeof value === "number" && value >= 0 && value <= MAX_PERCENT;

/** The file is public, so it holds hashes instead of ids. */
const hashUserId = async (id: string) => {
  const bytes = new TextEncoder().encode(`hydra-analytics:${id}`);
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join(
    ""
  );
};

const isListed = async (users: unknown, userId: string | null) => {
  if (!userId || !Array.isArray(users) || users.length === 0) return false;
  const hash = await hashUserId(userId);
  const today = new Date().toISOString().slice(0, 10);
  return users.some(
    (user: { hash?: unknown; until?: unknown } | null) =>
      user?.hash === hash &&
      typeof user.until === "string" &&
      today <= user.until
  );
};

const parse = async (
  value: unknown,
  userId: string | null
): Promise<Sampling> => {
  const { version, enabled, web, users } = (value ?? {}) as {
    version?: unknown;
    enabled?: unknown;
    web?: Record<string, unknown>;
    users?: unknown;
  };
  if (version !== 1 || enabled !== true) return NOBODY;
  if (await isListed(users, userId)) return { ...EVERYBODY, isListed: true };

  const { percent, errorsPercent, detailPercent } = web ?? {};
  if (
    !isPercent(percent) ||
    !isPercent(errorsPercent) ||
    !isPercent(detailPercent)
  ) {
    return NOBODY;
  }
  return {
    usage: percent,
    errors: errorsPercent,
    detail: detailPercent,
    isListed: false,
  };
};

/** The remote settings file. Null, and nobody sends, when it can't be read. */
export const fetchSampling = async (
  userId: string | null
): Promise<Sampling | null> => {
  try {
    const response = await fetch(env.analyticsConfigUrl, {
      credentials: "omit",
      referrerPolicy: "no-referrer",
      priority: "low",
    });
    return response.ok ? await parse(await response.json(), userId) : null;
  } catch {
    return null;
  }
};

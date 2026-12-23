import type { User, UserDetails } from "@types";

import { env } from "./env";
import { Emitter } from "./emitter";
import { bindSession, http, hydraApi } from "./hydra-api";
import { leveldb, levelKeys } from "./level";
import {
  noteSignedIn,
  noteSignedOut,
  track,
} from "@renderer/services/analytics";

export const CALLBACK_PATH = "/auth/callback";
const SIGN_IN_KEY = "hydra:sign-in";

interface SessionEvents extends Record<string, unknown> {
  signIn: void;
  signOut: void;
  accountUpdated: UserDetails;
}

export const sessionEvents = new Emitter<SessionEvents>();

let currentUser: User | null = null;

const hasActiveSubscription = () => {
  const expiresAt = currentUser?.subscription?.expiresAt;
  if (!expiresAt) return false;
  return new Date(expiresAt).getTime() > Date.now();
};

const persistUser = async (me: UserDetails | null) => {
  if (!me) {
    currentUser = null;
    await leveldb.del(levelKeys.user);
    return;
  }
  currentUser = {
    id: me.id,
    displayName: me.displayName,
    profileImageUrl: me.profileImageUrl,
    backgroundImageUrl: me.backgroundImageUrl,
    subscription: me.subscription,
  } as User;
  await leveldb.put(levelKeys.user, currentUser);
};

const clearLocalSession = async () => {
  const wasSignedIn = currentUser !== null;
  if (currentUser) noteSignedOut(currentUser.id);
  await persistUser(null);
  await Promise.allSettled([leveldb.clear(levelKeys.games)]);
  if (wasSignedIn) sessionEvents.emit("signOut", undefined);
};

bindSession({
  isSignedIn: () => currentUser !== null,
  hasActiveSubscription,
  refreshSubscription: async () => {
    await fetchMe();
  },
  onUnauthorized: () => {
    void clearLocalSession();
  },
});

let pendingMe: Promise<UserDetails | null> | null = null;

const requestMe = async (): Promise<UserDetails | null> => {
  try {
    const { data } = await http.get<UserDetails>("/profile/me");
    await persistUser(data);
    noteSignedIn(data.id);
    return data;
  } catch (error) {
    const status = (error as { response?: { status?: number } }).response
      ?.status;
    if (status === 401 || status === 403) {
      await clearLocalSession();
      return null;
    }
    throw error;
  }
};

/** Reads `/profile/me` with the session cookie; null when signed out. */
export const fetchMe = (): Promise<UserDetails | null> => {
  if (!pendingMe) {
    const request = requestMe().finally(() => {
      if (pendingMe === request) pendingMe = null;
    });
    pendingMe = request;
  }
  return pendingMe;
};

/** Restores the cached user right away, then confirms it with the API. */
export const restoreSession = async () => {
  currentUser = ((await leveldb.get(levelKeys.user)) as User | null) ?? null;
  const me = await fetchMe().catch(() => undefined);
  if (me === undefined) return currentUser;
  return me;
};

export const getCurrentUser = () => currentUser;
export const isSignedIn = () => currentUser !== null;
export { hasActiveSubscription };

const randomString = (length: number) => {
  const alphabet =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
  const bytes = crypto.getRandomValues(new Uint8Array(length));
  return Array.from(bytes, (byte) => alphabet[byte % alphabet.length]).join("");
};

const base64Url = (buffer: ArrayBuffer) =>
  btoa(String.fromCharCode(...new Uint8Array(buffer)))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");

const challengeOf = async (verifier: string) =>
  base64Url(
    await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier))
  );

const callbackUri = (state: string) =>
  `${location.origin}${CALLBACK_PATH}?state=${state}`;

/** Sends the visitor to Hydra Auth with a PKCE challenge (RFC 7636 S256). */
export const startSignIn = async (page = "/", language?: string) => {
  const state = randomString(24);
  const verifier = randomString(64);
  sessionStorage.setItem(
    SIGN_IN_KEY,
    JSON.stringify({
      state,
      verifier,
      returnTo: `${location.pathname}${location.search}${location.hash}`,
    })
  );
  const url = new URL(`${env.authUrl}${page}`);
  url.searchParams.set("return_to", callbackUri(state));
  url.searchParams.set("code_challenge", await challengeOf(verifier));
  url.searchParams.set("code_challenge_method", "S256");
  if (language) url.searchParams.set("lng", language);
  location.assign(url.toString());
};

const safeReturnPath = (value: unknown) =>
  typeof value === "string" &&
  value.startsWith("/") &&
  !value.startsWith("//") &&
  !value.startsWith("/\\") &&
  !value.startsWith(CALLBACK_PATH)
    ? value
    : "/";

/** On the callback page: trades the code for the session cookie. */
export const completeSignIn = async (): Promise<string> => {
  const params = new URLSearchParams(location.search);
  let stored: { state?: unknown; verifier?: unknown; returnTo?: unknown } = {};
  try {
    stored = JSON.parse(sessionStorage.getItem(SIGN_IN_KEY) ?? "{}");
  } finally {
    sessionStorage.removeItem(SIGN_IN_KEY);
  }
  const state = params.get("state");
  const code = params.get("code");
  if (
    !state ||
    !code ||
    stored.state !== state ||
    typeof stored.verifier !== "string"
  ) {
    throw new Error("Sign-in state does not match");
  }
  await http.post("/auth/web/exchange", {
    code,
    codeVerifier: stored.verifier,
    redirectUri: callbackUri(state),
  });
  const me = await fetchMe();
  if (me) {
    track("sign_in");
    sessionEvents.emit("signIn", undefined);
  }
  return safeReturnPath(stored.returnTo);
};

const SIGN_OUT_TIMEOUT_MS = 15_000;

export const signOut = async () => {
  track("sign_out");
  await hydraApi
    .post("/auth/web/logout", {
      needsAuth: false,
      timeout: SIGN_OUT_TIMEOUT_MS,
    })
    .catch(() => undefined);
  await clearLocalSession();
};

import { bridge } from "@renderer/platform";
import {
  onProfileDataMutation,
  prefetchOverview,
} from "@renderer/pages/profile/profile-widgets/layout/overview-api";
import { Feature, isFeatureCached } from "@renderer/hooks/use-feature";
import type { UserProfile } from "@types";

const PREFETCH_TTL_MS = 30_000;
const HOVER_DELAY_MS = 100;
const PROFILE_PATH = /^\/profile\/([^/?#]+)/;

interface Prefetched {
  at: number;
  promise: Promise<UserProfile>;
}

const prefetched = new Map<string, Prefetched>();

onProfileDataMutation(() => prefetched.clear());

export const userProfileUrl = (userId: string) => {
  const params = new URLSearchParams();
  params.append("shop", "steam");
  params.append("shop", "launchbox");
  return `/users/${userId}?${params.toString()}`;
};

export const requestUserProfile = (userId: string) =>
  bridge.hydraApi.get<UserProfile>(userProfileUrl(userId), {
    needsAuth: false,
  });

export function prefetchProfile(userId: string) {
  if (!userId || userId === "me") return;
  if (!isFeatureCached(Feature.ProfileLayout)) return;
  prefetchOverview(userId);
  const hit = prefetched.get(userId);
  if (hit && Date.now() - hit.at < PREFETCH_TTL_MS) return;
  const promise = requestUserProfile(userId);
  promise.catch(() => undefined);
  prefetched.set(userId, { at: Date.now(), promise });
}

export function prefetchOpenedProfile() {
  const match = PROFILE_PATH.exec(window.location.pathname);
  if (match) prefetchProfile(decodeURIComponent(match[1]));
}

export function takePrefetchedUserProfile(
  userId: string
): Promise<UserProfile> | null {
  const hit = prefetched.get(userId);
  if (!hit) return null;
  prefetched.delete(userId);
  return Date.now() - hit.at < PREFETCH_TTL_MS ? hit.promise : null;
}

const profileIdOf = (anchor: HTMLAnchorElement) => {
  const url = new URL(anchor.href, window.location.href);
  const path = url.hash.startsWith("#/") ? url.hash.slice(1) : url.pathname;
  const match = PROFILE_PATH.exec(path);
  return match ? decodeURIComponent(match[1]) : null;
};

const anchorOf = (target: EventTarget | null) =>
  target instanceof Element
    ? (target.closest("a[href]") as HTMLAnchorElement | null)
    : null;

if (typeof document !== "undefined") {
  let timer: number | undefined;
  let hovered: HTMLAnchorElement | null = null;

  const cancel = () => {
    window.clearTimeout(timer);
    hovered = null;
  };

  document.addEventListener(
    "pointerover",
    (event) => {
      const anchor = anchorOf(event.target);
      if (anchor === hovered) return;
      cancel();
      if (!anchor) return;
      const userId = profileIdOf(anchor);
      if (!userId) return;
      hovered = anchor;
      timer = window.setTimeout(() => prefetchProfile(userId), HOVER_DELAY_MS);
    },
    { passive: true }
  );

  document.addEventListener("pointerdown", () => cancel(), { passive: true });
}

import i18n from "i18next";
import { bridge, getCurrentUser } from "@renderer/platform";
import {
  HydraApiError,
  onHydraApiMutation,
} from "@renderer/platform/hydra-api";
import { Feature, isFeatureCached } from "@renderer/hooks/use-feature";
import type { UserGame } from "@types";
import { PROFILE_CHANGED_EVENT } from "../widgets/use-profile-generation";
import { isLayoutRules, type LayoutRules } from "./layout-rules";
import { rememberGameStats } from "./game-stats";
import { rememberWidgetPreviews } from "../registry/widget-previews";

export interface WireWidget {
  id: string;
  type: string;
  pos: { col: number; row: number };
  size: { w: number; h: number };
  settingsVersion: number;
  settings: Record<string, unknown>;
}

export interface WireLayout {
  schemaVersion: number;
  columns: number;
  widgets: WireWidget[];
}

export type OverviewSection = { type: string } & Record<string, unknown>;

export interface OverviewResponse {
  version: number;
  highlightColor: string | null;
  isDefault: boolean;
  layout: WireLayout;
  rules: LayoutRules;
  games: Record<string, UserGame>;
  widgets: Record<string, OverviewSection>;
  gameStats: Record<string, unknown> | null;
  errors: string[];
}

interface RawOverview {
  version?: number;
  highlightColor?: string | null;
  isDefault?: boolean;
  layout?: WireLayout | null;
  rules?: unknown;
  games?: Record<string, UserGame>;
  widgets?: Record<string, OverviewSection>;
  gameStats?: Record<string, unknown> | null;
  errors?: string[];
  widgetPreviewsBaseUrl?: unknown;
}

interface Entry {
  at: number;
  data: OverviewResponse | null;
  promise: Promise<OverviewResponse> | null;
}

const OVERVIEW_TTL_MS = 30_000;
const MAX_ENTRIES = 24;

const cache = new Map<string, Entry>();
let generation = 0;

const languageOf = () => i18n.language || "en";

const cacheKey = (userId: string, language: string) =>
  `${userId}:${getCurrentUser()?.id ?? "guest"}:${language}`;

const normalize = (raw: RawOverview): OverviewResponse => {
  if (!raw.layout || !isLayoutRules(raw.rules)) {
    throw new Error("profile overview is missing its layout or rules");
  }
  rememberWidgetPreviews(raw.widgetPreviewsBaseUrl);
  return {
    version: raw.version ?? 0,
    highlightColor: raw.highlightColor ?? null,
    isDefault: raw.isDefault ?? false,
    layout: raw.layout,
    rules: raw.rules,
    games: raw.games ?? {},
    widgets: raw.widgets ?? {},
    gameStats: raw.gameStats ?? null,
    errors: raw.errors ?? [],
  };
};

const shouldFallBack = (error: unknown) => {
  if (!(error instanceof HydraApiError)) return true;
  return error.status === null || error.status === 404 || error.status >= 500;
};

async function requestOverview(
  userId: string,
  language: string
): Promise<OverviewResponse> {
  try {
    const raw = await bridge.hydraApi.get<RawOverview>(
      `/users/${userId}/overview?language=${encodeURIComponent(language)}`,
      { needsAuth: false }
    );
    return normalize(raw);
  } catch (error) {
    if (!shouldFallBack(error)) throw error;
    const raw = await bridge.hydraApi.get<RawOverview>(
      `/users/${userId}/layout`,
      { needsAuth: false }
    );
    return normalize(raw);
  }
}

const trim = () => {
  while (cache.size > MAX_ENTRIES) {
    const oldest = cache.keys().next().value;
    if (oldest === undefined) return;
    cache.delete(oldest);
  }
};

export const peekOverview = (userId: string): OverviewResponse | null =>
  cache.get(cacheKey(userId, languageOf()))?.data ?? null;

export const isOverviewFresh = (userId: string) => {
  const entry = cache.get(cacheKey(userId, languageOf()));
  return (
    Boolean(entry?.data) && Date.now() - (entry?.at ?? 0) < OVERVIEW_TTL_MS
  );
};

export function loadOverview(userId: string): Promise<OverviewResponse> {
  const language = languageOf();
  const key = cacheKey(userId, language);
  const entry = cache.get(key);
  if (entry?.promise) return entry.promise;
  if (entry?.data && Date.now() - entry.at < OVERVIEW_TTL_MS) {
    rememberGameStats(userId, entry.data);
    return Promise.resolve(entry.data);
  }
  const requestedIn = generation;
  const promise = requestOverview(userId, language).then(
    (data) => {
      if (requestedIn !== generation) {
        if (cache.get(key)?.promise === promise) cache.delete(key);
        return data;
      }
      cache.delete(key);
      cache.set(key, { at: Date.now(), data, promise: null });
      trim();
      rememberGameStats(userId, data);
      return data;
    },
    (error) => {
      if (requestedIn !== generation) {
        if (cache.get(key)?.promise === promise) cache.delete(key);
        throw error;
      }
      if (entry?.data) {
        cache.set(key, { at: entry.at, data: entry.data, promise: null });
      } else {
        cache.delete(key);
      }
      throw error;
    }
  );
  cache.set(key, {
    at: entry?.at ?? 0,
    data: entry?.data ?? null,
    promise,
  });
  return promise;
}

export function reloadOverview(userId: string): Promise<OverviewResponse> {
  const key = cacheKey(userId, languageOf());
  const entry = cache.get(key);
  if (entry && !entry.promise) cache.set(key, { ...entry, at: 0 });
  return loadOverview(userId);
}

export function prefetchOverview(userId: string) {
  if (!userId || !isFeatureCached(Feature.ProfileLayout)) return;
  loadOverview(userId).catch(() => undefined);
}

export function invalidateOverview(userId?: string) {
  generation += 1;
  for (const key of [...cache.keys()]) {
    if (!userId || key.startsWith(`${userId}:`)) cache.delete(key);
  }
}

if (typeof window !== "undefined") {
  window.addEventListener(PROFILE_CHANGED_EVENT, () => invalidateOverview());
}

const KEEPS_OVERVIEW = [
  /^\/?profile\/layout(?:\/preview)?(?:[?#]|$)/,
  /^\/?auth\//,
];

export const onProfileDataMutation = (listener: () => void) =>
  onHydraApiMutation((url) => {
    if (KEEPS_OVERVIEW.some((pattern) => pattern.test(url))) return;
    listener();
  });

onProfileDataMutation(() => invalidateOverview());

type OverviewPatchListener = (userId: string) => void;

const patchListeners = new Set<OverviewPatchListener>();

export const onOverviewPatched = (listener: OverviewPatchListener) => {
  patchListeners.add(listener);
  return () => {
    patchListeners.delete(listener);
  };
};

const sameValue = (a: unknown, b: unknown): boolean => {
  if (Object.is(a, b)) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const left = a as Record<string, unknown>;
  const right = b as Record<string, unknown>;
  const keys = Object.keys(left);
  if (keys.length !== Object.keys(right).length) return false;
  return keys.every((key) => key in right && sameValue(left[key], right[key]));
};

export const deepEqual = sameValue;

export function patchOverviewLayout(
  userId: string,
  saved: { version: number; highlightColor: string; layout: WireLayout }
) {
  for (const [key, entry] of cache) {
    if (!key.startsWith(`${userId}:`) || !entry.data) continue;
    const previous = new Map(
      entry.data.layout.widgets.map((widget) => [widget.id, widget])
    );
    const widgets: Record<string, OverviewSection> = {};
    for (const widget of saved.layout.widgets) {
      const before = previous.get(widget.id);
      const section = entry.data.widgets[widget.id];
      if (
        before &&
        section &&
        before.type === widget.type &&
        sameValue(before.settings, widget.settings)
      ) {
        widgets[widget.id] = section;
      }
    }
    cache.set(key, {
      at: entry.at,
      promise: entry.promise,
      data: {
        ...entry.data,
        version: saved.version,
        highlightColor: saved.highlightColor,
        isDefault: false,
        layout: saved.layout,
        widgets,
        errors: [],
      },
    });
  }
  patchListeners.forEach((listener) => listener(userId));
}

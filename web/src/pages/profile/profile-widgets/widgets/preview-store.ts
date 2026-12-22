import { useSyncExternalStore } from "react";
import i18n from "i18next";
import { bridge } from "@renderer/platform";
import { HydraApiError } from "@renderer/platform/hydra-api";
import type { UserGame } from "@types";
import {
  createWidgetId,
  type WidgetSettings,
  type WidgetType,
} from "../layout/layout-document";
import {
  onProfileDataMutation,
  type OverviewSection,
} from "../layout/overview-api";
import { PROFILE_CHANGED_EVENT } from "./use-profile-generation";

const BATCH_DELAY_MS = 60;
const MAX_BATCH = 24;
const FRESH_MS = 30_000;
const RETRY_MS = 5_000;
const MAX_ENTRIES = 200;

export interface PreviewRequest {
  type: WidgetType;
  size: { w: number; h: number };
  settingsVersion: number;
  settings: WidgetSettings;
}

interface Entry {
  at: number;
  section: OverviewSection | null;
}

interface Batched {
  widgets?: Record<string, OverviewSection>;
  games?: Record<string, UserGame>;
  errors?: string[];
}

const entries = new Map<string, Entry>();
const queue = new Map<string, PreviewRequest>();
const inFlight = new Set<string>();
const listeners = new Set<() => void>();

let games: Readonly<Record<string, UserGame>> = {};
let version = 0;
let generation = 0;
let timer: number | null = null;
let unsupported = false;

const emit = () => {
  version += 1;
  listeners.forEach((listener) => listener());
};

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

const currentVersion = () => version;

export const usePreviewVersion = () =>
  useSyncExternalStore(subscribe, currentVersion, () => 0);

const stable = (value: unknown): string => {
  if (Array.isArray(value)) return `[${value.map(stable).join(",")}]`;
  if (!value || typeof value !== "object") return JSON.stringify(value) ?? "";
  const record = value as Record<string, unknown>;
  return `{${Object.keys(record)
    .sort()
    .filter((key) => record[key] !== undefined)
    .map((key) => `${JSON.stringify(key)}:${stable(record[key])}`)
    .join(",")}}`;
};

export const previewKey = (
  ownerId: string,
  type: string,
  settings: WidgetSettings
) => `${ownerId}:${i18n.language || "en"}:${type}:${stable(settings)}`;

export const previewSection = (key: string) =>
  entries.get(key)?.section ?? null;

export const previewGames = () => games;

export const isPreviewSupported = () => !unsupported;

export const isPreviewPending = (key: string) =>
  queue.has(key) || inFlight.has(key);

export const isPreviewSettled = (key: string) => entries.has(key);

const isFresh = (entry: Entry) =>
  Date.now() - entry.at < (entry.section ? FRESH_MS : RETRY_MS);

const remember = (key: string, section: OverviewSection | null) => {
  const previous = entries.get(key)?.section ?? null;
  entries.delete(key);
  entries.set(key, { at: Date.now(), section: section ?? previous });
  while (entries.size > MAX_ENTRIES) {
    const oldest = entries.keys().next().value;
    if (oldest === undefined) return;
    entries.delete(oldest);
  }
};

async function send(batch: [string, PreviewRequest][]) {
  const requestedIn = generation;
  const widgets = batch.map(([, request]) => ({
    id: createWidgetId(request.type),
    ...request,
  }));
  let answer: Batched | null = null;
  try {
    answer = await bridge.hydraApi.post<Batched>(
      `/profile/layout/preview?language=${encodeURIComponent(i18n.language || "en")}`,
      { data: { widgets } }
    );
  } catch (error) {
    const status = error instanceof HydraApiError ? error.status : 0;
    if (status === 404) unsupported = true;
    if (status === 400 && batch.length > 1) {
      await Promise.all(batch.map((item) => send([item])));
      return;
    }
  }
  batch.forEach(([key]) => inFlight.delete(key));
  if (requestedIn === generation) {
    if (answer?.games) games = { ...games, ...answer.games };
    batch.forEach(([key], index) => {
      const { id } = widgets[index];
      const section = answer?.errors?.includes(id)
        ? null
        : (answer?.widgets?.[id] ?? null);
      remember(key, section);
    });
  }
  emit();
}

function flush() {
  timer = null;
  const waiting = [...queue];
  queue.clear();
  waiting.forEach(([key]) => inFlight.add(key));
  for (let start = 0; start < waiting.length; start += MAX_BATCH) {
    void send(waiting.slice(start, start + MAX_BATCH));
  }
}

export function requestPreview(key: string, request: PreviewRequest) {
  if (unsupported || isPreviewPending(key)) return;
  const entry = entries.get(key);
  if (entry && isFresh(entry)) return;
  queue.set(key, request);
  if (timer !== null) window.clearTimeout(timer);
  timer = window.setTimeout(flush, BATCH_DELAY_MS);
  emit();
}

const markStale = () => {
  generation += 1;
  for (const entry of entries.values()) entry.at = 0;
  emit();
};

if (typeof window !== "undefined") {
  window.addEventListener(PROFILE_CHANGED_EVENT, markStale);
}
onProfileDataMutation(markStale);

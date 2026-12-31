import { useMemo, useSyncExternalStore } from "react";
import type { WidgetType } from "../layout/layout-document";
import type { StatsGame } from "./widget-registry";

const GAME_FOLDERS: Readonly<Record<string, string>> = {
  "black-myth-wukong": "black-myth-wukong/v1",
  "dave-the-diver": "dave-the-diver/v1",
  hades2: "hades-2",
  "nine-sols": "nine-sols/v1",
  re4: "resident-evil-4-2005/v2",
  "resident-evil-7": "resident-evil-7/v2",
};
const PROFILE_FOLDER = "profile";
const LOCAL_HOSTS = new Set(["localhost", "127.0.0.1", "[::1]"]);
const listeners = new Set<() => void>();
let baseUrl = "";

const trimBase = (base: string) => {
  let end = base.length;
  while (end > 0 && base[end - 1] === "/") end -= 1;
  return base.slice(0, end);
};

const isSafeBase = (base: string) => {
  try {
    const url = new URL(base);
    if (url.protocol === "https:") return true;
    return url.protocol === "http:" && LOCAL_HOSTS.has(url.hostname);
  } catch {
    return false;
  }
};

export function rememberWidgetPreviews(value: unknown) {
  if (typeof value !== "string" || !isSafeBase(value)) return;
  const next = trimBase(value);
  if (next === baseUrl) return;
  baseUrl = next;
  listeners.forEach((listener) => listener());
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

const useBaseUrl = () => useSyncExternalStore(subscribe, () => baseUrl);

/** Art beside the previews folder, or null before the first overview. */
export const widgetArtUrl = (path: string) =>
  baseUrl ? new URL(`../${path}`, `${baseUrl}/`).href : null;

const gameFolderUrl = (base: string, game: StatsGame) =>
  `${base}/${GAME_FOLDERS[game] ?? game}`;

const widgetPreviewUrl = (
  base: string,
  type: WidgetType,
  game: StatsGame | undefined
) => {
  const folder = game ? gameFolderUrl(base, game) : `${base}/${PROFILE_FOLDER}`;
  return `${folder}/${type}.webp`;
};

export const getWidgetPreviewUrl = (type: WidgetType, game: string | null) =>
  baseUrl ? widgetPreviewUrl(baseUrl, type, game as StatsGame) : null;

export function useWidgetPreviewUrl(
  type: WidgetType,
  game: StatsGame | undefined
): string | null {
  const base = useBaseUrl();
  return base ? widgetPreviewUrl(base, type, game) : null;
}

export function useWidgetPreviewUrls(
  widgets: readonly { type: WidgetType; game: StatsGame | undefined }[]
): readonly string[] {
  const base = useBaseUrl();
  return useMemo(
    () =>
      base
        ? widgets.map(({ type, game }) => widgetPreviewUrl(base, type, game))
        : [],
    [base, widgets]
  );
}

export function useGameIconUrl(game: StatsGame | null): string | null {
  const base = useBaseUrl();
  return base && game ? `${gameFolderUrl(base, game)}/icon.webp` : null;
}

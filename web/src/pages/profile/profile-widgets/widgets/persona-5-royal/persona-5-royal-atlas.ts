import { useEffect, useSyncExternalStore } from "react";

type Sheet = HTMLImageElement | "loading" | "failed";

const sheets = new Map<string, Sheet>();
const listeners = new Set<() => void>();

const settle = (src: string, sheet: Sheet) => {
  sheets.set(src, sheet);
  listeners.forEach((listener) => listener());
};

const load = (src: string) => {
  if (sheets.has(src)) return;
  sheets.set(src, "loading");
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.onload = () => settle(src, image);
  image.onerror = () => settle(src, "failed");
  image.src = src;
};

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export function useSheet(src: string | undefined): Sheet {
  const sheet = useSyncExternalStore(subscribe, () =>
    src ? (sheets.get(src) ?? "loading") : "failed"
  );
  useEffect(() => {
    if (src) load(src);
  }, [src]);
  return sheet;
}

export const readSheet = (src: string | undefined) => {
  if (!src) return null;
  load(src);
  const sheet = sheets.get(src);
  return sheet instanceof HTMLImageElement ? sheet : null;
};

export const hasFailed = (src: string) => sheets.get(src) === "failed";

export const useSettledSheets = () =>
  useSyncExternalStore(
    subscribe,
    () => [...sheets.values()].filter((sheet) => sheet !== "loading").length
  );

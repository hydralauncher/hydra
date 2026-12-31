import { useEffect, useState } from "react";
import { safeAssetBase } from "./asset-base";

const TEXT_RETRIES = 3;
const TEXT_RETRY_DELAY_MS = 5000;

export function createGameText<T>(
  empty: T,
  isText: (value: unknown) => value is T
): (assetsBaseUrl: string, file?: string) => T | null {
  const pending = new Map<string, Promise<T | null>>();
  const loaded = new Map<string, T>();

  const load = (url: string): Promise<T | null> => {
    const cached = pending.get(url);
    if (cached) return cached;
    const promise = fetch(url)
      .then((response) => (response.ok ? response.json() : null))
      .then((json: unknown) => {
        if (!isText(json)) return null;
        loaded.set(url, json);
        return json;
      })
      .catch(() => null)
      .then((text) => {
        if (!text) pending.delete(url);
        return text;
      });
    pending.set(url, promise);
    return promise;
  };

  return function useGameText(assetsBaseUrl, file = "text.json") {
    const base = safeAssetBase(assetsBaseUrl);
    const url = base ? `${base}/${file}` : "";
    const [state, setState] = useState<{ url: string; text: T } | null>(() => {
      const text = url ? loaded.get(url) : undefined;
      return text ? { url, text } : null;
    });

    useEffect(() => {
      if (!url) return;
      const known = loaded.get(url);
      if (known) {
        setState((current) =>
          current?.url === url && current.text === known
            ? current
            : { url, text: known }
        );
        return;
      }
      let cancelled = false;
      let timer: number | undefined;
      const attempt = (tries: number) => {
        load(url)
          .then((next) => {
            if (cancelled) return;
            if (next) {
              setState({ url, text: next });
              return;
            }
            setState((current) =>
              current?.url === url ? current : { url, text: empty }
            );
            if (tries >= TEXT_RETRIES) return;
            timer = window.setTimeout(
              () => attempt(tries + 1),
              TEXT_RETRY_DELAY_MS * (tries + 1)
            );
          })
          .catch(() => undefined);
      };
      attempt(0);
      return () => {
        cancelled = true;
        window.clearTimeout(timer);
      };
    }, [url]);

    if (!url) return empty;
    return state?.url === url ? state.text : null;
  };
}

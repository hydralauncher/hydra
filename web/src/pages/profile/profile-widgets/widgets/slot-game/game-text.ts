import { useEffect, useState } from "react";
import { safeAssetBase } from "./asset-base";

const TEXT_RETRIES = 3;
const TEXT_RETRY_DELAY_MS = 5000;

export function createGameText<T>(
  empty: T,
  isText: (value: unknown) => value is T
): (assetsBaseUrl: string) => T | null {
  const pending = new Map<string, Promise<T | null>>();
  const loaded = new Map<string, T>();

  const load = (base: string): Promise<T | null> => {
    const cached = pending.get(base);
    if (cached) return cached;
    const promise = fetch(`${base}/text.json`)
      .then((response) => (response.ok ? response.json() : null))
      .then((json: unknown) => {
        if (!isText(json)) return null;
        loaded.set(base, json);
        return json;
      })
      .catch(() => null)
      .then((text) => {
        if (!text) pending.delete(base);
        return text;
      });
    pending.set(base, promise);
    return promise;
  };

  return function useGameText(assetsBaseUrl) {
    const base = safeAssetBase(assetsBaseUrl);
    const [state, setState] = useState<{ base: string; text: T } | null>(() => {
      const text = base ? loaded.get(base) : undefined;
      return text ? { base, text } : null;
    });

    useEffect(() => {
      if (!base) return;
      const known = loaded.get(base);
      if (known) {
        setState((current) =>
          current?.base === base && current.text === known
            ? current
            : { base, text: known }
        );
        return;
      }
      let cancelled = false;
      let timer: number | undefined;
      const attempt = (tries: number) => {
        load(base)
          .then((next) => {
            if (cancelled) return;
            if (next) {
              setState({ base, text: next });
              return;
            }
            setState((current) =>
              current?.base === base ? current : { base, text: empty }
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
    }, [base]);

    if (!base) return empty;
    return state?.base === base ? state.text : null;
  };
}

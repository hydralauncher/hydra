import { useEffect, useState } from "react";
import { isRecord } from "./slot-section";

type Category = Record<string, unknown>;

export interface LangTable {
  [category: string]: Category | undefined;
}

export interface GameText {
  str: Record<string, LangTable | undefined>;
}

const EMPTY_TEXT: GameText = { str: {} };

const TEXT_RETRIES = 3;
const TEXT_RETRY_DELAY_MS = 5000;
const LOCAL_HOSTS = new Set(["localhost", "127.0.0.1", "[::1]"]);

const texts = new Map<string, Promise<GameText | null>>();
const loadedTexts = new Map<string, GameText>();

const trimBase = (base: string) => {
  let end = base.length;
  while (end > 0 && base[end - 1] === "/") end -= 1;
  return base.slice(0, end);
};

const isSafeBase = (base: string) => {
  try {
    const url = new URL(base, window.location.href);
    if (url.protocol === "https:") return true;
    return url.protocol === "http:" && LOCAL_HOSTS.has(url.hostname);
  } catch {
    return false;
  }
};

const isGameText = (value: unknown): value is GameText =>
  isRecord(value) && isRecord(value.str);

function loadText(base: string): Promise<GameText | null> {
  const cached = texts.get(base);
  if (cached) return cached;
  const promise = fetch(`${base}/text.json`)
    .then((response) => (response.ok ? response.json() : null))
    .then((json: unknown) => {
      if (!isGameText(json)) return null;
      loadedTexts.set(base, json);
      return json;
    })
    .catch(() => null)
    .then((text) => {
      if (!text) texts.delete(base);
      return text;
    });
  texts.set(base, promise);
  return promise;
}

export function useGameText(assetsBaseUrl: string): GameText | null {
  const base = isSafeBase(assetsBaseUrl) ? trimBase(assetsBaseUrl) : "";
  const [state, setState] = useState<{
    base: string;
    text: GameText;
  } | null>(() => {
    const text = base ? loadedTexts.get(base) : undefined;
    return text ? { base, text } : null;
  });

  useEffect(() => {
    if (!base) return;
    const known = loadedTexts.get(base);
    if (known) {
      setState((current) =>
        current?.base === base ? current : { base, text: known }
      );
      return;
    }
    let cancelled = false;
    let timer: number | undefined;
    const attempt = (tries: number) => {
      loadText(base)
        .then((next) => {
          if (cancelled) return;
          if (next) {
            setState({ base, text: next });
            return;
          }
          if (tries >= TEXT_RETRIES) {
            setState((current) =>
              current?.base === base ? current : { base, text: EMPTY_TEXT }
            );
            return;
          }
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

  if (!base) return EMPTY_TEXT;
  return state?.base === base ? state.text : null;
}

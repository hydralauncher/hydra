import { useEffect, useState } from "react";
import { safeAssetBase } from "./asset-base";

const INDEX_RETRIES = 3;
const INDEX_RETRY_DELAY_MS = 5000;

export interface AssetItem {
  path: string;
  w: number;
  h: number;
  frames?: number;
  frameW?: number;
  fps?: number;
}

interface AssetIndex {
  items: Record<string, AssetItem>;
  fonts?: Record<
    string,
    { family?: string; path: string; weight?: string; lazy?: boolean }
  >;
}

export interface GameArt {
  src: (id: string) => string | undefined;
  item: (id: string) => AssetItem | null;
}

const indexes = new Map<string, Promise<AssetIndex | null>>();
const loaded = new Map<string, AssetIndex>();
const fonts = new Set<string>();

const fontSource = (base: string, path: string) => {
  try {
    const root = new URL(`${base}/`, window.location.href);
    const url = new URL(path, root);
    if (url.origin !== root.origin || !url.pathname.startsWith(root.pathname)) {
      return null;
    }
    return `url(${JSON.stringify(url.href)})`;
  } catch {
    return null;
  }
};

const isAssetIndex = (value: unknown): value is AssetIndex => {
  if (!value || typeof value !== "object") return false;
  const raw = value as Partial<AssetIndex>;
  return Boolean(raw.items) && typeof raw.items === "object";
};

function loadFont(
  key: string,
  family: string,
  source: string,
  weight: string | undefined,
  tries: number
) {
  new FontFace(family, source, {
    display: "swap",
    ...(weight ? { weight } : {}),
  })
    .load()
    .then((ready) => document.fonts.add(ready))
    .catch(() => {
      if (tries >= INDEX_RETRIES) {
        fonts.delete(key);
        return;
      }
      window.setTimeout(
        () => loadFont(key, family, source, weight, tries + 1),
        INDEX_RETRY_DELAY_MS * (tries + 1)
      );
    });
}

function loadFontOnFirstUse(
  key: string,
  family: string,
  source: string,
  weight: string | undefined
) {
  const face = new FontFace(family, source, { display: "block" });
  document.fonts.add(face);
  face.loaded.catch(() => {
    document.fonts.delete(face);
    loadFont(key, family, source, weight, 1);
  });
}

function loadFonts(base: string, index: AssetIndex) {
  if (typeof FontFace === "undefined") return;
  for (const [name, font] of Object.entries(index.fonts ?? {})) {
    if (!font?.path) continue;
    const source = fontSource(base, font.path);
    if (!source) continue;
    const family = font.family || name;
    const key = `${family}|${font.weight ?? ""}|${source}`;
    if (fonts.has(key)) continue;
    fonts.add(key);
    if (font.lazy) loadFontOnFirstUse(key, family, source, font.weight);
    else loadFont(key, family, source, font.weight, 0);
  }
}

function loadIndex(base: string): Promise<AssetIndex | null> {
  const cached = indexes.get(base);
  if (cached) return cached;
  const promise = fetch(`${base}/index.json`, { cache: "no-cache" })
    .then((response) => (response.ok ? response.json() : null))
    .then((json: unknown) => {
      if (!isAssetIndex(json)) return null;
      loaded.set(base, json);
      loadFonts(base, json);
      return json;
    })
    .catch(() => null)
    .then((index) => {
      if (!index) indexes.delete(base);
      return index;
    });
  indexes.set(base, promise);
  return promise;
}

const artOf = (
  base: string,
  index: AssetIndex,
  fallback: string | undefined
): GameArt => {
  const item = (id: string) => index.items[id] ?? null;
  return {
    item,
    src: (id) => {
      const found = item(id) ?? (fallback ? item(fallback) : null);
      return found ? `${base}/${found.path}` : undefined;
    },
  };
};

const NO_ART: GameArt = {
  item: () => null,
  src: () => undefined,
};

export function useGameArt(
  assetsBaseUrl: string,
  fallback?: string
): GameArt | null {
  const base = safeAssetBase(assetsBaseUrl);
  const [art, setArt] = useState<{ base: string; art: GameArt } | null>(() => {
    const index = base ? loaded.get(base) : undefined;
    return index ? { base, art: artOf(base, index, fallback) } : null;
  });

  useEffect(() => {
    if (!base) return;
    const index = loaded.get(base);
    if (index) {
      loadFonts(base, index);
      setArt((current) =>
        current?.base === base
          ? current
          : { base, art: artOf(base, index, fallback) }
      );
      return;
    }
    let cancelled = false;
    let timer: number | undefined;
    const attempt = (tries: number) => {
      loadIndex(base)
        .then((next) => {
          if (cancelled) return;
          if (next) {
            setArt({ base, art: artOf(base, next, fallback) });
            return;
          }
          setArt((current) =>
            current?.base === base ? current : { base, art: NO_ART }
          );
          if (tries >= INDEX_RETRIES) return;
          timer = window.setTimeout(
            () => attempt(tries + 1),
            INDEX_RETRY_DELAY_MS * (tries + 1)
          );
        })
        .catch(() => undefined);
    };
    attempt(0);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [base, fallback]);

  if (!base) return NO_ART;
  return art?.base === base ? art.art : null;
}

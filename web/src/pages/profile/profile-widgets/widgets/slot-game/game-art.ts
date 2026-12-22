import { useEffect, useState } from "react";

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
  fonts?: Record<string, { family: string; path: string; weight?: string }>;
}

export interface GameArt {
  src: (id: string) => string | undefined;
  item: (id: string) => AssetItem | null;
}

const indexes = new Map<string, Promise<AssetIndex | null>>();
const loaded = new Map<string, AssetIndex>();
const fonts = new Set<string>();

const trimBase = (base: string) => {
  let end = base.length;
  while (end > 0 && base[end - 1] === "/") end -= 1;
  return base.slice(0, end);
};

const LOCAL_HOSTS = new Set(["localhost", "127.0.0.1", "[::1]"]);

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

const isSafeBase = (base: string) => {
  try {
    const url = new URL(base, window.location.href);
    if (url.protocol === "https:") return true;
    return url.protocol === "http:" && LOCAL_HOSTS.has(url.hostname);
  } catch {
    return false;
  }
};

const isAssetIndex = (value: unknown): value is AssetIndex => {
  if (!value || typeof value !== "object") return false;
  const raw = value as Partial<AssetIndex>;
  return Boolean(raw.items) && typeof raw.items === "object";
};

function loadFonts(base: string, index: AssetIndex) {
  if (fonts.has(base) || typeof FontFace === "undefined") return;
  fonts.add(base);
  for (const font of Object.values(index.fonts ?? {})) {
    if (!font?.family || !font.path) continue;
    const source = fontSource(base, font.path);
    if (!source) continue;
    new FontFace(font.family, source, {
      display: "swap",
      ...(font.weight ? { weight: font.weight } : {}),
    })
      .load()
      .then((ready) => document.fonts.add(ready))
      .catch(() => fonts.delete(base));
  }
}

function loadIndex(base: string): Promise<AssetIndex | null> {
  const cached = indexes.get(base);
  if (cached) return cached;
  const promise = fetch(`${base}/index.json`)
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
  const base = isSafeBase(assetsBaseUrl) ? trimBase(assetsBaseUrl) : "";
  const [art, setArt] = useState<{ base: string; art: GameArt } | null>(() => {
    const index = base ? loaded.get(base) : undefined;
    return index ? { base, art: artOf(base, index, fallback) } : null;
  });

  useEffect(() => {
    if (!base) return;
    const index = loaded.get(base);
    if (index) {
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

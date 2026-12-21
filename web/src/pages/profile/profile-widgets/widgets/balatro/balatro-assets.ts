import { useEffect, useState } from "react";

export const BALATRO_FONT = "m6x11plus";
const FALLBACK_ID = "c_base";

interface AssetItem {
  path: string;
  w: number;
  h: number;
  frames?: number;
  frameW?: number;
  fps?: number;
}

interface AssetIndex {
  items: Record<string, AssetItem>;
  fonts: Record<string, { family: string; path: string }>;
}

export interface BalatroArt {
  src: (id: string) => string;
  item: (id: string) => AssetItem | null;
}

const indexes = new Map<string, Promise<AssetIndex | null>>();
const loaded = new Map<string, AssetIndex>();
const fonts = new Set<string>();

const trimBase = (base: string) => base.replace(/\/+$/, "");

const isSafeBase = (base: string) => {
  try {
    const url = new URL(base, window.location.href);
    return url.protocol === "https:" || url.protocol === "http:";
  } catch {
    return false;
  }
};

const isAssetIndex = (value: unknown): value is AssetIndex => {
  if (!value || typeof value !== "object") return false;
  const raw = value as Partial<AssetIndex>;
  return Boolean(raw.items) && typeof raw.items === "object";
};

function loadFont(base: string, index: AssetIndex) {
  if (fonts.has(base) || typeof FontFace === "undefined") return;
  const font = index.fonts?.[BALATRO_FONT];
  if (!font?.path) return;
  fonts.add(base);
  const face = new FontFace(BALATRO_FONT, `url("${base}/${font.path}")`, {
    display: "swap",
  });
  face
    .load()
    .then((ready) => document.fonts.add(ready))
    .catch(() => fonts.delete(base));
}

function loadIndex(base: string): Promise<AssetIndex | null> {
  const cached = indexes.get(base);
  if (cached) return cached;
  const promise = fetch(`${base}/index.json`)
    .then((response) => (response.ok ? response.json() : null))
    .then((json: unknown) => {
      if (!isAssetIndex(json)) return null;
      loaded.set(base, json);
      loadFont(base, json);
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

const artOf = (base: string, index: AssetIndex): BalatroArt => {
  const item = (id: string) => index.items[id] ?? null;
  return {
    item,
    src: (id) => {
      const found = item(id) ?? item(FALLBACK_ID);
      return found ? `${base}/${found.path}` : "";
    },
  };
};

export function useBalatroArt(assetsBaseUrl: string): BalatroArt | null {
  const base = isSafeBase(assetsBaseUrl) ? trimBase(assetsBaseUrl) : "";
  const [art, setArt] = useState<{ base: string; art: BalatroArt } | null>(
    () => {
      const index = base ? loaded.get(base) : undefined;
      return index ? { base, art: artOf(base, index) } : null;
    }
  );

  useEffect(() => {
    if (!base) return;
    const index = loaded.get(base);
    if (index) {
      setArt((current) =>
        current?.base === base ? current : { base, art: artOf(base, index) }
      );
      return;
    }
    let cancelled = false;
    loadIndex(base).then((next) => {
      if (!cancelled && next) setArt({ base, art: artOf(base, next) });
    });
    return () => {
      cancelled = true;
    };
  }, [base]);

  return art?.base === base ? art.art : null;
}

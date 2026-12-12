import { BrowserLevel } from "browser-level";

import { isStaging } from "./env";

type ValueEncoding = "json" | "utf8";

// Same layout as the desktop app's database: a root store plus named
// sublevels, every value JSON-encoded unless a root key asks for utf8.
// Like the desktop app, staging and production never share a database.
export const db = new BrowserLevel<string, unknown>(
  isStaging ? "hydra-db-staging" : "hydra-db",
  {
    valueEncoding: "json",
  }
);

type Sublevel<V> = ReturnType<typeof db.sublevel<string, V>>;

const sublevels = new Map<string, Sublevel<unknown>>();

export const getSublevel = <V = unknown>(name: string): Sublevel<V> => {
  let sublevel = sublevels.get(name);
  if (!sublevel) {
    sublevel = db.sublevel<string, unknown>(name, { valueEncoding: "json" });
    sublevels.set(name, sublevel);
  }
  return sublevel as unknown as Sublevel<V>;
};

const ready = db.open();

export const leveldb = {
  async get(
    key: string,
    sublevelName?: string | null,
    valueEncoding: ValueEncoding = "json"
  ): Promise<unknown> {
    await ready;
    const value = sublevelName
      ? await getSublevel(sublevelName).get(key)
      : await db.get(key, { valueEncoding });
    return value ?? null;
  },

  async put(
    key: string,
    value: unknown,
    sublevelName?: string | null,
    valueEncoding: ValueEncoding = "json"
  ): Promise<void> {
    await ready;
    if (sublevelName) {
      await getSublevel(sublevelName).put(key, value);
      return;
    }
    await db.put(key, value, { valueEncoding });
  },

  async del(key: string, sublevelName?: string | null): Promise<void> {
    await ready;
    if (sublevelName) {
      await getSublevel(sublevelName).del(key);
      return;
    }
    await db.del(key);
  },

  async clear(sublevelName: string): Promise<void> {
    await ready;
    await getSublevel(sublevelName).clear();
  },

  async values(sublevelName: string): Promise<unknown[]> {
    await ready;
    return getSublevel(sublevelName).values().all();
  },

  async iterator(sublevelName: string): Promise<[string, unknown][]> {
    await ready;
    return getSublevel(sublevelName).iterator().all();
  },
};

export const levelKeys = {
  game: (shop: string, objectId: string) => `${shop}:${objectId}`,
  games: "games",
  user: "user",
  themes: "themes",
  userPreferences: "userPreferences",
  language: "language",
  downloadSources: "downloadSources",
  localNotifications: "localNotifications",
  gameShopAssets: "gameShopAssets",
  gameShopCache: "gameShopCache",
  gameShopCacheItem: (shop: string, objectId: string, language: string) =>
    `${shop}:${objectId}:${language}`,
};

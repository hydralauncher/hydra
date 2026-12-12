import { bridge } from "@renderer/platform";
class LevelDBService {
  get(
    key: string,
    sublevelName?: string | null,
    valueEncoding?: "json" | "utf8"
  ): Promise<unknown> {
    return bridge.leveldb.get(key, sublevelName, valueEncoding);
  }

  put(
    key: string,
    value: unknown,
    sublevelName?: string | null,
    valueEncoding?: "json" | "utf8"
  ): Promise<void> {
    return bridge.leveldb.put(key, value, sublevelName, valueEncoding);
  }

  del(key: string, sublevelName?: string | null): Promise<void> {
    return bridge.leveldb.del(key, sublevelName);
  }

  clear(sublevelName: string): Promise<void> {
    return bridge.leveldb.clear(sublevelName);
  }

  values(sublevelName: string): Promise<unknown[]> {
    return bridge.leveldb.values(sublevelName);
  }

  iterator(sublevelName: string): Promise<[string, unknown][]> {
    return bridge.leveldb.iterator(sublevelName);
  }
}

export const levelDBService = new LevelDBService();

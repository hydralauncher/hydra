const LOCAL_HOSTS = new Set(["localhost", "127.0.0.1", "[::1]"]);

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

export const safeAssetBase = (base: string): string =>
  isSafeBase(base) ? trimBase(base) : "";

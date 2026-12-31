// Runs in a hoster's engine before its script. Builds `ctx`, `URL` and
// `URLSearchParams` on `__host`, a small set of functions that take and return
// strings, so the app only has to bind those (see README.md).
(() => {
  const host = globalThis.__host;
  delete globalThis.__host;

  const ISOLATED_TIMEOUT_MS = 1000;

  const parse = (text) => (text == null ? undefined : JSON.parse(text));
  const encode = (text) =>
    encodeURIComponent(text)
      .replace(/[!'()~]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`)
      .replace(/%20/g, "+");
  const decode = (text) => {
    const spaced = text.replace(/\+/g, " ");
    try {
      return decodeURIComponent(spaced);
    } catch {
      return spaced;
    }
  };

  class URLSearchParams {
    #pairs;
    #changed;
    constructor(init = "", changed = () => {}) {
      this.#changed = changed;
      this.#pairs =
        typeof init === "string"
          ? init
              .replace(/^\?/, "")
              .split("&")
              .filter(Boolean)
              .map((pair) => {
                const at = pair.indexOf("=");
                return at < 0
                  ? [decode(pair), ""]
                  : [decode(pair.slice(0, at)), decode(pair.slice(at + 1))];
              })
          : Object.entries(init).map(([name, value]) => [name, String(value)]);
    }
    get(name) {
      return this.#pairs.find(([key]) => key === name)?.[1] ?? null;
    }
    has(name) {
      return this.#pairs.some(([key]) => key === name);
    }
    set(name, value) {
      this.#pairs = this.#pairs.filter(([key]) => key !== name);
      this.#pairs.push([name, String(value)]);
      this.#changed();
    }
    toString() {
      return this.#pairs.map((pair) => pair.map(encode).join("=")).join("&");
    }
  }

  class URL {
    constructor(url, base) {
      const parts = parse(host.parseUrl(String(url), base == null ? "" : String(base)));
      if (!parts) throw new TypeError(`Invalid URL: ${url}`);
      Object.assign(this, parts);
      this.searchParams = new URLSearchParams(parts.search, () => {
        this.search = `?${this.searchParams}`;
        this.href = this.href.split(/[?#]/)[0] + this.search + this.hash;
      });
    }
    toString() {
      return this.href;
    }
  }

  const request = async (method, url, options = {}) => {
    const { form, ...rest } = options;
    if (form) {
      rest.body = new URLSearchParams(form).toString();
      rest.headers = {
        "Content-Type": "application/x-www-form-urlencoded",
        ...rest.headers,
      };
    }
    const response = parse(
      await host.request(JSON.stringify({ ...rest, method, url: String(url) })),
    );
    const all = (name) =>
      response.headers
        .filter(([key]) => key.toLowerCase() === name.toLowerCase())
        .map(([, value]) => value);
    return {
      status: response.status,
      ok: response.status >= 200 && response.status < 300,
      url: response.url,
      headers: { get: (name) => all(name)[0] ?? null, getAll: all },
      text: () => response.body,
      json: () => {
        try {
          return JSON.parse(response.body);
        } catch {
          return null;
        }
      },
    };
  };

  const info = parse(host.info());

  globalThis.URL = URL;
  globalThis.URLSearchParams = URLSearchParams;
  globalThis.__ctx = {
    http: {
      get: (url, options) => request("GET", url, options),
      head: (url, options) => request("HEAD", url, options),
      post: (url, options) => request("POST", url, options),
    },
    page: {
      load: async (url) => void (await host.pageLoad(String(url))),
      eval: async (script) => parse(await host.pageEval(String(script))),
    },
    storage: {
      get: (key) => parse(host.storageGet(key)),
      set: (key, value, { ttlSeconds = 0 } = {}) =>
        void host.storageSet(key, JSON.stringify(value), ttlSeconds),
    },
    settings: info.settings,
    userAgent: info.userAgent,
    sha256: (text) => host.sha256(String(text)),
    base64Decode: (text) => host.base64Decode(String(text)),
    sleep: async (ms) => void (await host.sleep(ms)),
    runIsolated: (code, { timeoutMs = ISOLATED_TIMEOUT_MS } = {}) =>
      parse(host.runIsolated(code, timeoutMs)),
    error: (code, message = code) => Object.assign(new Error(message), { code }),
    log: {
      info: (message) => void host.log("info", String(message)),
      warn: (message) => void host.log("warn", String(message)),
    },
  };
})();

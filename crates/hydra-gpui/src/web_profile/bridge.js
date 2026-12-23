(() => {
  if (window.top !== window || window.__hydraHost) return;
  const config = __HYDRA_CONFIG__;
  const TOKEN_TTL_MS = 4 * 60 * 1000;
  const TOKEN_WAIT_MS = 30000;
  const CONTENT_CHECK_MS = 50;
  const BANNER_REDRAW_MS = 500;
  const BANNER_COPY_OPACITY = 0.01;
  const SIGN_OUT_PATH = "/auth/web/logout";
  const PROFILE_PATH = "/profile";
  const BANNER_SELECTOR =
    ".profile-showcase-hero__banner > img, .profile-hero__background-image";

  const post = (message) => {
    const payload = JSON.stringify(message);
    if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(payload);
    else if (window.ipc) window.ipc.postMessage(payload);
  };

  let token = null;
  let tokenAt = 0;
  let waiting = [];
  let timer = null;

  const receiveToken = (value) => {
    clearTimeout(timer);
    timer = null;
    token = value || null;
    tokenAt = Date.now();
    const callbacks = waiting;
    waiting = [];
    callbacks.forEach((callback) => callback(token));
  };

  const withToken = (callback) => {
    if (tokenAt && Date.now() - tokenAt < TOKEN_TTL_MS) return callback(token);
    waiting.push(callback);
    if (timer) return;
    timer = setTimeout(() => receiveToken(token), TOKEN_WAIT_MS);
    post({ type: "token" });
  };

  const forgetToken = () => {
    token = null;
    tokenAt = 0;
  };

  const requests = (method, path, sentMethod, url) => {
    try {
      const { pathname } = new URL(url, location.href);
      return sentMethod.toUpperCase() === method && pathname.endsWith(path);
    } catch {
      return false;
    }
  };

  const needsAuth = (url) => {
    try {
      const target = new URL(url, location.href);
      if (target.origin === location.origin) return target.pathname.startsWith("/api/");
      return !!config.apiBase && target.href.startsWith(config.apiBase + "/");
    } catch {
      return false;
    }
  };

  const xhr = XMLHttpRequest.prototype;
  const open = xhr.open;
  const send = xhr.send;
  const setHeader = xhr.setRequestHeader;
  xhr.open = function (method, url, ...rest) {
    this.__hydraAuth = needsAuth(String(url));
    this.__hydraHasAuth = false;
    if (this.__hydraAuth && requests("POST", SIGN_OUT_PATH, String(method), String(url))) {
      this.addEventListener(
        "loadend",
        () => {
          forgetToken();
          post({ type: "sign-out" });
        },
        { once: true }
      );
    }
    if (this.__hydraAuth && requests("PATCH", PROFILE_PATH, String(method), String(url))) {
      this.addEventListener(
        "load",
        () => {
          if (this.status >= 200 && this.status < 300) post({ type: "profile-saved" });
        },
        { once: true }
      );
    }
    return open.call(this, method, url, ...rest);
  };
  xhr.setRequestHeader = function (name, value) {
    if (String(name).toLowerCase() === "authorization") this.__hydraHasAuth = true;
    return setHeader.call(this, name, value);
  };
  xhr.send = function (body) {
    if (!this.__hydraAuth || this.__hydraHasAuth) return send.call(this, body);
    withToken((value) => {
      if (value) setHeader.call(this, "Authorization", "Bearer " + value);
      send.call(this, body);
    });
  };

  const nativeFetch = window.fetch.bind(window);
  window.fetch = (input, init) => {
    const url = input instanceof Request ? input.url : String(input);
    if (!needsAuth(url)) return nativeFetch(input, init);
    return new Promise((resolve) => withToken(resolve)).then((value) => {
      const request = new Request(input, init);
      if (value && !request.headers.has("Authorization")) {
        request.headers.set("Authorization", "Bearer " + value);
      }
      return nativeFetch(request);
    });
  };

  const inProfile = (path) => path === "/profile" || path.startsWith("/profile/");

  const appPath = (url) => {
    const target = new URL(url, location.href);
    if (target.origin !== location.origin || inProfile(target.pathname)) return null;
    return target.pathname + target.search;
  };

  const gameOf = (element) => {
    const anchor = element.closest("a[href]");
    if (!anchor) return null;
    const target = new URL(anchor.href, location.href);
    const parts = target.pathname.split("/").filter(Boolean);
    if (target.origin !== location.origin || parts[0] !== "game" || parts.length < 3) return null;
    return { shop: parts[1], objectId: parts[2] };
  };

  document.addEventListener(
    "click",
    (event) => {
      if (event.defaultPrevented || event.button !== 0) return;
      const anchor = event.target instanceof Element && event.target.closest("a[href]");
      const path = anchor && appPath(anchor.href);
      if (!path) return;
      event.preventDefault();
      event.stopPropagation();
      post({ type: "navigate", path, title: anchor.getAttribute("aria-label") || undefined });
    },
    true
  );

  document.addEventListener(
    "contextmenu",
    (event) => {
      const element = event.target instanceof Element ? event.target : null;
      if (element && element.closest("input, textarea, [contenteditable='true']")) return;
      event.preventDefault();
      const game = element && gameOf(element);
      if (!game) return;
      event.stopPropagation();
      post({ type: "context-menu", ...game, x: event.clientX, y: event.clientY });
    },
    true
  );

  const nativeReplaceState = history.replaceState;

  const postLocation = (replace) => {
    if (inProfile(location.pathname)) {
      post({ type: "location", path: location.pathname, replace });
    }
  };

  for (const name of ["pushState", "replaceState"]) {
    const original = history[name];
    history[name] = function (state, title, url) {
      const result = original.call(this, state, title, url);
      const path = url == null ? null : appPath(String(url));
      if (path) {
        post({ type: "navigate", path });
        if (name === "pushState") setTimeout(() => history.back(), 0);
      } else if (url != null) {
        postLocation(name === "replaceState");
      }
      return result;
    };
  }

  window.addEventListener("popstate", (event) => {
    if (event.isTrusted) postLocation(true);
  });

  const openProfile = (path) => {
    if (location.pathname === path) return;
    nativeReplaceState.call(history, null, "", path);
    window.dispatchEvent(new PopStateEvent("popstate", { state: null }));
  };

  const addStyle = () => {
    if (document.getElementById("hydra-host-style")) return;
    const element = document.createElement("style");
    element.id = "hydra-host-style";
    element.textContent = config.css;
    (document.head || document.documentElement).appendChild(element);
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", addStyle);
  else addStyle();

  const ignoreAsyncDecoding = () => {
    const { setAttribute } = Element.prototype;
    HTMLImageElement.prototype.setAttribute = function (name, value) {
      if (name !== "decoding") setAttribute.call(this, name, value);
    };
  };

  const keepBannerDecoded = () => {
    const box = document.createElement("div");
    box.style.cssText =
      "position:fixed;top:0;left:0;width:1px;height:1px;overflow:hidden;pointer-events:none";
    box.style.opacity = BANNER_COPY_OPACITY;
    const copy = box.appendChild(new Image());
    setInterval(() => {
      const banner = document.querySelector(BANNER_SELECTOR);
      if (!banner) return copy.removeAttribute("src");
      if (copy.src !== banner.src) copy.src = banner.src;
      if (banner.getBoundingClientRect().bottom > 0) return;
      document.body.appendChild(box);
      requestAnimationFrame(() => setTimeout(() => box.remove()));
    }, BANNER_REDRAW_MS);
  };
  if (config.limitImageMemory) {
    ignoreAsyncDecoding();
    keepBannerDecoded();
  }

  const refresh = () => window.dispatchEvent(new Event("hydra:profile-changed"));

  window.__hydraHost = { token: receiveToken, refresh, open: openProfile };

  post({ type: "ready", path: location.pathname });

  const waitForContent = setInterval(() => {
    const content = document.querySelector("main.app-shell > article.container");
    if (!content || !content.textContent.trim()) return;
    clearInterval(waitForContent);
    post({ type: "rendered" });
  }, CONTENT_CHECK_MS);
})();

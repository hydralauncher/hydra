(() => {
  if (window.top !== window || window.__hydraHost) return;
  const config = __HYDRA_CONFIG__;
  const EDITABLE = "input, textarea, select, [contenteditable='true']";
  const READ_METHODS = ["GET", "HEAD", "OPTIONS"];
  const TOKEN_TTL_MS = 4 * 60 * 1000;
  const TOKEN_WAIT_MS = 30000;
  const CONTENT_CHECK_MS = 50;
  const WRITE_GAP_MS = 300;
  const SIGN_OUT_PATH = "/auth/web/logout";
  const PROFILE_PATH = "/profile";

  const post = (message) => {
    const payload = JSON.stringify(message);
    if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(payload);
    else if (window.ipc) window.ipc.postMessage(payload);
  };

  const nativeReplaceState = history.replaceState;
  const inProfile = (path) => path === "/profile" || path.startsWith("/profile/");

  const requestedPath = location.hash.slice(1);
  if (inProfile(requestedPath)) {
    nativeReplaceState.call(history, null, "", requestedPath + location.search);
  }

  let writes = 0;
  let lastWriteAt = -WRITE_GAP_MS;
  let leaving = false;

  const postIdle = () => {
    if (!leaving || writes > 0) return;
    const remaining = lastWriteAt + WRITE_GAP_MS - performance.now();
    if (remaining > 0) setTimeout(postIdle, remaining);
    else post({ type: "idle" });
  };

  const isWrite = (method) => !READ_METHODS.includes(String(method).toUpperCase());

  const finishWrite = () => {
    writes -= 1;
    lastWriteAt = performance.now();
    postIdle();
  };

  const leave = () => {
    leaving = true;
    postIdle();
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
    this.__hydraWrites = isWrite(method);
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
    if (this.__hydraWrites) {
      writes += 1;
      this.addEventListener("loadend", finishWrite, { once: true });
    }
    if (!this.__hydraAuth || this.__hydraHasAuth) return send.call(this, body);
    withToken((value) => {
      if (value) setHeader.call(this, "Authorization", "Bearer " + value);
      send.call(this, body);
    });
  };

  const nativeFetch = window.fetch.bind(window);
  const sendFetch = (input, init) => {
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
  window.fetch = (input, init) => {
    const method = (init && init.method) || (input instanceof Request ? input.method : "GET");
    const response = sendFetch(input, init);
    if (isWrite(method)) {
      writes += 1;
      response.then(finishWrite, finishWrite);
    }
    return response;
  };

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

  const isInternal = (anchor) => new URL(anchor.href, location.href).origin === location.origin;

  const hasModifier = (event) => event.ctrlKey || event.metaKey || event.shiftKey || event.altKey;

  document.addEventListener(
    "click",
    (event) => {
      if (event.defaultPrevented || event.button !== 0) return;
      const anchor = event.target instanceof Element && event.target.closest("a[href]");
      if (!anchor) return;
      const path = appPath(anchor.href);
      if (!path) {
        if (!isInternal(anchor) || !hasModifier(event)) return;
        event.preventDefault();
        event.stopPropagation();
        anchor.click();
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      post({ type: "navigate", path, title: anchor.getAttribute("aria-label") || undefined });
    },
    true
  );

  document.addEventListener(
    "auxclick",
    (event) => {
      const anchor = event.target instanceof Element && event.target.closest("a[href]");
      if (anchor && isInternal(anchor)) event.preventDefault();
    },
    true
  );

  document.addEventListener(
    "dragstart",
    (event) => {
      const element = event.target instanceof Element ? event.target : event.target.parentElement;
      if (!element || !element.closest("[draggable='true']")) event.preventDefault();
    },
    true
  );

  window.addEventListener(
    "keydown",
    (event) => {
      if (!event.ctrlKey && !event.metaKey) return;
      if (event.key.toLowerCase() === "r" && !event.altKey && !event.shiftKey) {
        event.preventDefault();
        event.stopPropagation();
        if (!event.repeat) post({ type: "reload" });
        return;
      }
      const element = event.target instanceof Element ? event.target : null;
      if (!element || !element.closest(EDITABLE)) event.preventDefault();
    },
    true
  );

  document.addEventListener(
    "contextmenu",
    (event) => {
      const element = event.target instanceof Element ? event.target : null;
      if (element && element.closest(EDITABLE)) return;
      event.preventDefault();
      const game = element && gameOf(element);
      if (!game) return;
      event.stopPropagation();
      post({ type: "context-menu", ...game, x: event.clientX, y: event.clientY });
    },
    true
  );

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

  const refresh = () => window.dispatchEvent(new Event("hydra:profile-changed"));

  window.__hydraHost = { token: receiveToken, refresh, open: openProfile, leave };

  post({ type: "ready", path: location.pathname });

  const waitForContent = setInterval(() => {
    const content = document.querySelector("main.app-shell > article.container");
    if (!content || !content.textContent.trim()) return;
    clearInterval(waitForContent);
    post({ type: "rendered" });
  }, CONTENT_CHECK_MS);
})();

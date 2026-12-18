(() => {
  if (window.__hydraHost) return;
  const config = __HYDRA_CONFIG__;
  const post = (message) => {
    const payload = JSON.stringify(message);
    if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(payload);
    else if (window.ipc) window.ipc.postMessage(payload);
  };

  const TOKEN_TTL_MS = 4 * 60 * 1000;
  let token = null;
  let tokenAt = 0;
  let waiting = [];
  let asked = false;

  const withToken = (callback) => {
    if (tokenAt && Date.now() - tokenAt < TOKEN_TTL_MS) return callback(token);
    waiting.push(callback);
    if (asked) return;
    asked = true;
    post({ type: "token" });
    setTimeout(() => receiveToken(token), 5000);
  };

  const receiveToken = (value) => {
    asked = false;
    token = value || null;
    tokenAt = Date.now();
    const callbacks = waiting;
    waiting = [];
    callbacks.forEach((callback) => callback(token));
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

  const open = XMLHttpRequest.prototype.open;
  const send = XMLHttpRequest.prototype.send;
  const setHeader = XMLHttpRequest.prototype.setRequestHeader;
  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    this.__hydraAuth = needsAuth(String(url));
    this.__hydraHasAuth = false;
    return open.call(this, method, url, ...rest);
  };
  XMLHttpRequest.prototype.setRequestHeader = function (name, value) {
    if (String(name).toLowerCase() === "authorization") this.__hydraHasAuth = true;
    return setHeader.call(this, name, value);
  };
  XMLHttpRequest.prototype.send = function (body) {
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

  const inProfile = (path) => path.startsWith("/profile/") || path === "/profile";

  const hostPath = (url) => {
    const target = new URL(url, location.href);
    if (target.origin !== location.origin) return null;
    if (inProfile(target.pathname)) return null;
    return target.pathname + target.search;
  };

  document.addEventListener(
    "click",
    (event) => {
      if (event.defaultPrevented || event.button !== 0) return;
      const anchor = event.target instanceof Element && event.target.closest("a[href]");
      if (!anchor) return;
      const path = hostPath(anchor.href);
      if (!path) return;
      event.preventDefault();
      event.stopPropagation();
      post({ type: "navigate", path, title: anchor.getAttribute("aria-label") || undefined });
    },
    true
  );

  const gameOf = (element) => {
    for (let node = element; node && node !== document; node = node.parentElement) {
      if (!(node instanceof HTMLAnchorElement) || !node.href) continue;
      const target = new URL(node.href, location.href);
      const parts = target.pathname.split("/").filter(Boolean);
      if (target.origin === location.origin && parts[0] === "game" && parts.length >= 3) {
        return { shop: parts[1], objectId: parts[2] };
      }
    }
    return null;
  };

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

  for (const name of ["pushState", "replaceState"]) {
    const original = history[name];
    history[name] = function (state, title, url) {
      const result = original.call(this, state, title, url);
      const path = url == null ? null : hostPath(String(url));
      if (path) {
        post({ type: "navigate", path });
        if (name === "pushState") setTimeout(() => history.back(), 0);
      }
      return result;
    };
  }

  const style = () => {
    if (document.getElementById("hydra-host-style")) return;
    const element = document.createElement("style");
    element.id = "hydra-host-style";
    element.textContent = config.css;
    (document.head || document.documentElement).appendChild(element);
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", style);
  else style();

  window.__hydraHost = { token: receiveToken };
})();

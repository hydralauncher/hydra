interface HostWindow {
  ipc?: { postMessage: (message: string) => void };
  chrome?: { webview?: { postMessage: (message: unknown) => void } };
  hydraHost?: { postMessage: (message: string) => void };
}

export type HostMessage =
  | {
      type: "navigate";
      path: string;
      title?: string;
      modal?: "options" | "repacks";
    }
  | {
      type: "library-changed";
      shop: string;
      objectId: string;
      favorite?: boolean;
      pinned?: boolean;
      removed?: boolean;
    }
  | { type: "ready"; renderer: string }
  | { type: "hydra-cloud"; feature: string };

export const postToHost = (message: HostMessage) => {
  const host = window as unknown as HostWindow;
  const payload = JSON.stringify(message);
  if (host.hydraHost) return host.hydraHost.postMessage(payload);
  if (host.ipc) return host.ipc.postMessage(payload);
  if (host.chrome?.webview) return host.chrome.webview.postMessage(payload);
  console.info("[hydra-host]", payload);
};

const LANGUAGE = /^[a-z]{2,3}(-[A-Za-z]{2,4})?$/;

const validLanguage = (value: string | null) =>
  value && LANGUAGE.test(value) ? value : null;

export const hostLanguage = () =>
  validLanguage(new URLSearchParams(location.search).get("lang")) ??
  validLanguage(sessionStorage.getItem("hydra:host-language")) ??
  navigator.language;

const language = validLanguage(
  new URLSearchParams(location.search).get("lang")
);
if (language) sessionStorage.setItem("hydra:host-language", language);

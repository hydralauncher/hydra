interface HostWindow {
  ipc?: { postMessage: (message: string) => void };
  chrome?: { webview?: { postMessage: (message: unknown) => void } };
  hydraHost?: { postMessage: (message: string) => void };
}

export type HostMessage =
  { type: "navigate"; path: string } | { type: "ready"; renderer: string };

export const postToHost = (message: HostMessage) => {
  const host = window as unknown as HostWindow;
  const payload = JSON.stringify(message);
  if (host.hydraHost) return host.hydraHost.postMessage(payload);
  if (host.ipc) return host.ipc.postMessage(payload);
  if (host.chrome?.webview) return host.chrome.webview.postMessage(payload);
  console.info("[hydra-host]", payload);
};

export const hostLanguage = () =>
  new URLSearchParams(location.search).get("lang") ??
  sessionStorage.getItem("hydra:host-language") ??
  navigator.language;

const language = new URLSearchParams(location.search).get("lang");
if (language) sessionStorage.setItem("hydra:host-language", language);

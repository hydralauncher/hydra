import { CasePlayer } from "./engine/player.js";

const MAX_RATIO = 2;
const REST_DELAY_MS = 20_000;

const files = import.meta.glob<string>("./engine/stock/*", {
  eager: true,
  query: "?url",
  import: "default",
});

const stock = Object.fromEntries(
  Object.entries(files).map(([path, url]) => [
    path.replace(/^.*\/|\.\w+$/g, ""),
    url,
  ])
);

/** One player draws every case on the page, so there is one WebGL context. */
export const casePlayer = new CasePlayer({
  stock,
  ratio: Math.min(MAX_RATIO, Math.max(1, window.devicePixelRatio)),
});

export function removeCaseView(id: string) {
  casePlayer.remove(id);
  window.setTimeout(() => casePlayer.rest(), REST_DELAY_MS);
}

export { ANGLES } from "./engine/player.js";

import { widgetArtUrl } from "../../registry/widget-previews";
import { CasePlayer } from "./engine/player.js";

const MAX_RATIO = 2;
const REST_DELAY_MS = 20_000;

/** Files stay cached for months, so a changed file needs a new folder. */
const ART_FOLDER = "game-case/v1";
const FILE_TYPES: Readonly<Record<string, string>> = {
  molds: "json",
  nintendo: "png",
};

const stock = (name: string) =>
  widgetArtUrl(`${ART_FOLDER}/${name}.${FILE_TYPES[name] ?? "jpg"}`);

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

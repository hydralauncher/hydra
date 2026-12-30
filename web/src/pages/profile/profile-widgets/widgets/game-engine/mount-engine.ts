import { attachDragBars } from "./drag-bars";
import { engineSheet, loadEngineFonts } from "./engine-style";
import type { CreateEngine, EngineLook, EnginePage } from "./engine-types";
import { attachHoverRows } from "./hover-rows";
import { mountStage } from "./stage";
import { attachTips } from "./tip-layer";

export interface MountInput<D> {
  host: HTMLElement;
  createEngine: CreateEngine<D>;
  look: EngineLook;
  base: string;
  data: D;
  tile: string;
  size: string;
  label: string;
  language: string;
  locale: string;
}

export function mountEngine<D>({
  host,
  createEngine,
  look,
  base,
  data,
  tile,
  size,
  label,
  language,
  locale,
}: MountInput<D>): () => void {
  const abort = new AbortController();
  const { signal } = abort;
  const root = host.shadowRoot ?? host.attachShadow({ mode: "open" });
  const sheet = engineSheet(look, base);
  const svg = look.svg ?? "";
  const fonts = loadEngineFonts(
    look.fonts?.filter(
      ({ languages }) => !languages || languages.includes(language)
    ),
    base
  );
  root.adoptedStyleSheets = [sheet];

  const element = document.createElement("div");
  element.className = "page emb";
  element.lang = locale;
  element.innerHTML = svg;
  const backdrop = document.createElement("div");
  backdrop.className = "embk";
  backdrop.inert = true;
  backdrop.setAttribute("aria-hidden", "true");
  const board = document.createElement("div");
  board.id = "pf";
  board.className = "pf";
  element.append(backdrop, board);
  root.replaceChildren(element);

  const page: EnginePage = {
    element,
    board,
    signal,
    query: (selector) => element.querySelector(selector),
    queryAll: (selector) => element.querySelectorAll(selector),
    listen: (type, listener, capture = false) =>
      element.addEventListener(type, listener as EventListener, {
        capture,
        signal,
      }),
    onResize: (listener) => {
      const observer = new ResizeObserver(listener);
      observer.observe(host);
      signal.addEventListener("abort", () => observer.disconnect());
    },
  };

  const stop = () => {
    abort.abort();
    root.replaceChildren();
  };

  try {
    const engine = createEngine({ page, data, language, base });
    attachDragBars(page, engine.drags);
    attachHoverRows(page, engine.hovers);
    mountStage({
      host,
      board,
      backdrop,
      engine,
      tile,
      size,
      label,
      fonts,
      signal,
    });
    attachTips({ page, engine, sheet, svg });
  } catch (error) {
    stop();
    throw error;
  }
  return stop;
}

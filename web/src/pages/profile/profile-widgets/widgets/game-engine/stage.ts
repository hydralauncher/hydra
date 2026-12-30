import type { EngineTile, GameEngine } from "./engine-types";

const MAX_SCALE = 1.2;
const BACKDROP_ZOOM = 1.12;
const FLOAT_MARGIN_PX = 12;
const LATE_REFIT_MS = 1500;
const VISIBLE_MARGIN = "80px";
const ENTRANCES = new Set(["in", "pop"]);

const plainText = (html: string) => {
  const holder = document.createElement("template");
  holder.innerHTML = html.replaceAll("<", " <");
  return (holder.content.textContent ?? "").replaceAll(/\s+/g, " ").trim();
};

const skipEntrance = (tile: HTMLElement) => {
  tile.style.animationName = getComputedStyle(tile)
    .animationName.split(", ")
    .map((name) => (ENTRANCES.has(name) ? "none" : name))
    .join(", ");
};

function nameItems(tile: HTMLElement, engine: GameEngine, label: string) {
  for (const item of tile.querySelectorAll<HTMLElement>("[data-tip]")) {
    if (item.closest("svg") || item.tagName === "BUTTON") continue;
    if (item.hasAttribute("aria-label")) continue;
    const own = plainText(item.innerHTML);
    const tip = plainText(engine.tips.get(item.dataset.tip ?? "") ?? "");
    const prefix = own && !tip.startsWith(own) ? `${own}. ` : "";
    item.setAttribute("role", "img");
    item.setAttribute("aria-label", prefix + tip || label);
  }
}

function hidePictures(tile: HTMLElement) {
  for (const picture of tile.querySelectorAll("canvas,video,svg")) {
    const named = picture.closest("[role=img],[role=button]");
    if (named && picture.closest("[role=img]") !== tile) continue;
    if (picture.getAttribute("role")) continue;
    if (picture.querySelector("[tabindex]")) continue;
    picture.setAttribute("aria-hidden", "true");
  }
}

function nameTile(
  tile: HTMLElement,
  engine: GameEngine,
  spec: EngineTile,
  label: string
) {
  const isSlider = tile.getAttribute("role") === "slider";
  const text = isSlider
    ? (tile.getAttribute("aria-valuetext") ?? "")
    : spec.summary();
  tile.setAttribute("aria-label", text ? `${label}: ${text}` : label);
  if (!isSlider && tile.getAttribute("role") !== "listbox") {
    const hasControls = tile.querySelector("button,[tabindex]");
    tile.setAttribute("role", hasControls ? "group" : "img");
  }
  nameItems(tile, engine, label);
  hidePictures(tile);
}

function paintBackdrop(
  backdrop: HTMLElement,
  tile: HTMLElement,
  width: number,
  height: number,
  zoom: number
) {
  const copy = tile.cloneNode(true) as HTMLElement;
  copy.classList.remove("zz");
  copy.querySelectorAll("[id]").forEach((node) => node.removeAttribute("id"));
  const canvases = [...tile.querySelectorAll("canvas")];
  copy.querySelectorAll("canvas").forEach((canvas, index) => {
    const source = canvases[index];
    if (source.width && source.height) {
      canvas.getContext("2d")?.drawImage(source, 0, 0);
    }
  });
  copy.style.animation = "none";
  copy.style.width = `${width}px`;
  copy.style.height = `${height}px`;
  const frame = document.createElement("div");
  frame.className = "pf";
  frame.append(copy);
  Object.assign(frame.style, {
    position: "absolute",
    left: "50%",
    top: "50%",
    width: `${width}px`,
    height: `${height}px`,
    margin: `${-height / 2}px 0 0 ${-width / 2}px`,
    transform: `scale(${zoom.toFixed(3)})`,
  });
  backdrop.replaceChildren(frame);
}

export interface StageInput {
  host: HTMLElement;
  board: HTMLElement;
  backdrop: HTMLElement;
  engine: GameEngine;
  tile: string;
  size: string;
  label: string;
  fonts: Promise<void>;
  signal: AbortSignal;
}

export function mountStage({
  host,
  board,
  backdrop,
  engine,
  tile: name,
  size,
  label,
  fonts,
  signal,
}: StageInput) {
  const spec = engine.tiles[name];
  let natural: { width: number; height: number } | null = null;
  let fitted = "";
  let current: HTMLElement | null = null;
  let hasEntered = false;

  const markSize = (tile: HTMLElement) => {
    if (size === spec.base) return;
    tile.dataset.z = size;
    tile.classList.add("szt", `v${size.replace("x", "")}`);
  };

  const fit = () => {
    const tile = board.firstElementChild as HTMLElement | null;
    const width = host.clientWidth;
    const height = host.clientHeight;
    if (!tile || !width || !height) return;
    const key = `${width}x${height}`;
    if (tile === current && key === fitted) return;
    if (tile !== current) {
      natural = null;
      tile.style.setProperty("--i", "0");
      tile.classList.remove("zz");
    }
    tile.style.width = "";
    tile.style.height = "";
    board.style.width = "max-content";
    natural ??= { width: tile.offsetWidth, height: tile.offsetHeight };
    const { width: w, height: h } = natural;
    if (!w || !h) return;
    const margin = spec.mode === "float" ? FLOAT_MARGIN_PX : 0;
    const scale = Math.min(
      width / (w + margin),
      height / (h + margin),
      MAX_SCALE
    );
    const boxWidth = width / scale;
    const boxHeight = height / scale;
    tile.style.setProperty("--ex", `${((boxWidth - w) / 2).toFixed(2)}px`);
    tile.style.setProperty("--xk", (boxWidth / w).toFixed(4));
    tile.style.setProperty("--ey", `${((boxHeight - h) / 2).toFixed(2)}px`);
    if (spec.mode !== "fill") {
      const isFloat = spec.mode === "float";
      const round = (value: number, digits: number) =>
        isFloat ? value : value.toFixed(digits);
      const x = round((width - w * scale) / 2, 2);
      const y = round((height - h * scale) / 2, 2);
      board.style.transform = `translate(${x}px,${y}px) scale(${round(scale, 4)})`;
      const isLoose = boxWidth - w > 1 || boxHeight - h > 1;
      if (spec.mode === "center" && isLoose) {
        const zoom = Math.max(width / w, height / h) * BACKDROP_ZOOM;
        paintBackdrop(backdrop, tile, w, h, zoom);
      } else {
        backdrop.replaceChildren();
      }
    } else {
      board.style.transform = `scale(${scale.toFixed(4)})`;
      tile.style.width = `${boxWidth.toFixed(2)}px`;
      tile.style.height = `${boxHeight.toFixed(2)}px`;
    }
    fitted = key;
    current = tile;
  };

  const refit = () => {
    fitted = "";
    fit();
  };

  const visibility = new IntersectionObserver(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        target.classList.toggle("zz", !isIntersecting);
      }
    },
    { rootMargin: VISIBLE_MARGIN }
  );

  const settle = () => {
    visibility.disconnect();
    const tile = board.firstElementChild as HTMLElement | null;
    if (!tile) return;
    markSize(tile);
    nameTile(tile, engine, spec, label);
    if (hasEntered) skipEntrance(tile);
    fit();
    visibility.observe(tile);
  };

  board.addEventListener("animationend", (event) => {
    if (event.target !== board.firstElementChild || event.pseudoElement) return;
    if (!ENTRANCES.has(event.animationName)) return;
    hasEntered = true;
    skipEntrance(event.target as HTMLElement);
  });

  board.innerHTML = spec.sizes[size]();
  markSize(board.firstElementChild as HTMLElement);
  engine.onMount?.();
  engine.fitText();
  settle();

  const changes = new MutationObserver(settle);
  changes.observe(board, { childList: true });
  const resize = new ResizeObserver(fit);
  resize.observe(host);
  const settled = setTimeout(refit, LATE_REFIT_MS);
  fonts
    .then(() => document.fonts.ready)
    .then(() => {
      if (signal.aborted) return;
      engine.fitText();
      refit();
    })
    .catch(() => undefined);

  signal.addEventListener("abort", () => {
    clearTimeout(settled);
    changes.disconnect();
    resize.disconnect();
    visibility.disconnect();
  });
}

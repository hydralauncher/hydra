import type { EnginePage, GameEngine } from "./engine-types";

const EDGE_PX = 8;
const DEFAULT_MARGIN_PX = 16;

interface TipLayerInput {
  page: EnginePage;
  engine: GameEngine;
  sheet: CSSStyleSheet;
  svg: string;
}

export function attachTips({ page, engine, sheet, svg }: TipLayerInput) {
  let layer: { host: HTMLElement; tip: HTMLElement } | null = null;
  let currentId = "";
  let target: HTMLElement | null = null;

  const open = () => {
    if (layer) return layer;
    const host = document.createElement("div");
    host.setAttribute("aria-hidden", "true");
    Object.assign(host.style, {
      position: "fixed",
      inset: "0",
      pointerEvents: "none",
      zIndex: "2147483000",
    });
    const root = host.attachShadow({ mode: "open" });
    root.adoptedStyleSheets = [sheet];
    const body = document.createElement("div");
    body.className = "page";
    body.lang = page.element.lang;
    body.innerHTML = svg;
    const tip = document.createElement("div");
    tip.id = "tip";
    body.append(tip);
    root.append(body);
    document.body.append(host);
    layer = { host, tip };
    return layer;
  };

  const hide = () => {
    layer?.tip.classList.remove("on");
    currentId = "";
  };

  const place = (x: number, y: number, isFocus = false) => {
    if (!layer) return;
    const { tip } = layer;
    if (engine.placeTip && target) {
      engine.placeTip({ tip, target, x, y, isFocus });
      return;
    }
    const width = tip.offsetWidth;
    const height = tip.offsetHeight;
    const margin = engine.tipMargin?.(tip) ?? DEFAULT_MARGIN_PX;
    let left = x + margin + 8;
    let top = y + margin;
    const fixedLeft = target ? engine.tipLeft?.(target) : null;
    if (fixedLeft && fixedLeft + width <= innerWidth - EDGE_PX) {
      left = fixedLeft;
    } else if (left + width > innerWidth - EDGE_PX - margin / 2) {
      left = x - width - margin - 8;
    }
    if (top + height > innerHeight - EDGE_PX - margin / 2) {
      top = y - height - margin;
    }
    tip.style.left = `${Math.max(margin, Math.min(left, innerWidth - width - margin))}px`;
    tip.style.top = `${Math.max(margin, Math.min(top, innerHeight - height - margin))}px`;
  };

  const show = (
    element: HTMLElement,
    x: number,
    y: number,
    isFocus = false
  ) => {
    const id = element.dataset.tip ?? "";
    const html = engine.tips.get(id);
    if (!html) {
      hide();
      return;
    }
    const { tip } = open();
    target = element;
    if (currentId !== id) {
      currentId = id;
      tip.innerHTML = html;
      engine.decorateTip?.(tip);
      tip.classList.remove("on");
      tip.getBoundingClientRect();
    }
    tip.classList.add("on");
    place(x, y, isFocus);
  };

  const tipOf = (event: Event) =>
    (event.target as Element).closest<HTMLElement>("[data-tip]");

  page.listen("mouseover", (event: MouseEvent) => {
    const element = tipOf(event);
    if (element) show(element, event.clientX, event.clientY);
    else hide();
  });
  page.listen("mousemove", (event: MouseEvent) => {
    if (currentId) place(event.clientX, event.clientY);
  });
  page.element.addEventListener("mouseleave", hide);
  page.listen("focusin", (event: FocusEvent) => {
    const element = tipOf(event);
    if (!element) {
      hide();
      return;
    }
    const box = element.getBoundingClientRect();
    show(element, box.right, box.top, true);
  });
  page.listen("focusout", hide);
  page.listen("keydown", (event: KeyboardEvent) => {
    if (event.key === "Escape") hide();
  });
  window.addEventListener("scroll", hide, {
    capture: true,
    passive: true,
    signal: page.signal,
  });
  page.signal.addEventListener("abort", () => layer?.host.remove());
}

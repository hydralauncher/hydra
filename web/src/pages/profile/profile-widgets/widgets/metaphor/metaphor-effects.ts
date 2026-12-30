import { useEffect, useLayoutEffect, type RefObject } from "react";

const SEEDS = ["1", "4", "7", "2"];
const WOBBLE_MS = 130;

let wobblers = 0;
let timer: number | undefined;
let step = 0;

export function useWobble() {
  useEffect(() => {
    wobblers += 1;
    timer ??= window.setInterval(() => {
      if (document.hidden) return;
      step = (step + 1) % SEEDS.length;
      document
        .querySelectorAll(".mf-wob-noise")
        .forEach((noise) => noise.setAttribute("seed", SEEDS[step]));
    }, WOBBLE_MS);
    return () => {
      wobblers -= 1;
      if (wobblers > 0) return;
      window.clearInterval(timer);
      timer = undefined;
    };
  }, []);
}

const TITLES = ".mf-fw, .mf-pw, .mf-ct, .mf-bw, .mf-gw";

const shrinkFont = (
  element: HTMLElement,
  fits: (element: HTMLElement) => boolean,
  min: number
) => {
  element.style.fontSize = "";
  let size = Number.parseFloat(getComputedStyle(element).fontSize);
  while (!fits(element) && size > min) {
    size -= 0.5;
    element.style.fontSize = `${size}px`;
  }
};

function fitTexts(root: HTMLElement) {
  root.querySelectorAll<HTMLElement>(".mf-hbr").forEach((element) => {
    const host = element.parentElement;
    if (!host || !element.offsetWidth) return;
    element.style.setProperty(
      "--mf-sx",
      ((host.offsetWidth * 1.08) / element.offsetWidth).toFixed(2)
    );
  });
  root.querySelectorAll<HTMLElement>("[data-fw]").forEach((element) => {
    shrinkFont(element, (e) => e.scrollWidth <= e.clientWidth + 1, 8);
  });
  root.querySelectorAll<HTMLElement>("[data-mh]").forEach((element) => {
    const max = Number(element.dataset.mh);
    shrinkFont(element, (e) => e.scrollHeight <= max + 1, 7);
  });
  const designWidth = Number(root.dataset.width);
  root.querySelectorAll<HTMLElement>(TITLES).forEach((element) => {
    element.style.scale = "";
    const tile = element.closest<HTMLElement>(".mf-tl");
    if (!tile) return;
    const max = Math.min(tile.clientWidth, designWidth) - 16;
    const width = element.scrollWidth;
    if (width <= max) return;
    element.style.transformOrigin = element.classList.contains("mf-fw")
      ? "0 100%"
      : "0 0";
    element.style.scale = (max / width).toFixed(3);
  });
  root.querySelectorAll<HTMLElement>("[data-mw]").forEach((element) => {
    element.style.scale = "";
    const max = Number(element.dataset.mw);
    const width = element.scrollWidth;
    if (width > max) element.style.scale = (max / width).toFixed(3);
  });
}

export function useMetaphorFit(ref: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    if (ref.current) fitTexts(ref.current);
  });
  useEffect(() => {
    let cancelled = false;
    void document.fonts?.ready.then(() => {
      if (!cancelled && ref.current) fitTexts(ref.current);
    });
    const onLoaded = () => {
      if (ref.current) fitTexts(ref.current);
    };
    document.fonts?.addEventListener("loadingdone", onLoaded);
    const content = new MutationObserver(onLoaded);
    if (ref.current) {
      content.observe(ref.current, {
        childList: true,
        characterData: true,
        subtree: true,
      });
    }
    return () => {
      cancelled = true;
      content.disconnect();
      document.fonts?.removeEventListener("loadingdone", onLoaded);
    };
  }, [ref]);
}

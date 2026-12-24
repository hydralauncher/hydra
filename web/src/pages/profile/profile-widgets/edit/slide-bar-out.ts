import { prefersReducedMotion } from "../canvas/drop-motion";

const SLIDE_MS = 280;
const SLIDE_EASE = "cubic-bezier(.5,0,.8,.4)";
const CLEARANCE = 28;

/**
 * Slides a copy of the bar out of the layer, because React removes the real
 * bar as soon as editing ends.
 */
export function slideBarOut(layer: HTMLElement | null) {
  const bar = layer?.querySelector<HTMLElement>(".edit-bar");
  if (!layer || !bar?.animate || prefersReducedMotion()) return;
  const area = layer.getBoundingClientRect();
  const box = bar.getBoundingClientRect();

  const stage = document.createElement("div");
  stage.className = "edit-layer";
  stage.inert = true;
  // The layer clears its position as soon as editing ends.
  stage.style.cssText = `left: ${area.left}px; top: ${area.top}px; right: auto; bottom: auto; width: ${area.width}px; height: ${area.height}px`;
  const copy = bar.cloneNode(true) as HTMLElement;
  copy.style.cssText = `position: absolute; left: ${box.left - area.left}px; top: ${box.top - area.top}px; width: ${box.width}px; animation: none; pointer-events: none`;
  stage.append(copy);
  document.body.append(stage);
  bar.style.visibility = "hidden";

  const slide = copy.animate(
    [
      { translate: "0 0" },
      { translate: `0 ${area.bottom - box.top + CLEARANCE}px` },
    ],
    { duration: SLIDE_MS, easing: SLIDE_EASE, fill: "forwards" }
  );
  slide.onfinish = () => stage.remove();
  slide.oncancel = () => stage.remove();
}

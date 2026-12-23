import { prefersReducedMotion, widgetEl } from "./drop-motion";

const TOP_MARGIN = 16;
const BOTTOM_MARGIN = 96;
const BAR_SPACE = 80;

export function scrollParent(el: HTMLElement | null): HTMLElement {
  let node = el?.parentElement ?? null;
  while (node) {
    const { overflowY } = getComputedStyle(node);
    if (
      (overflowY === "auto" || overflowY === "scroll") &&
      node.scrollHeight > node.clientHeight
    ) {
      return node;
    }
    node = node.parentElement;
  }
  return (document.scrollingElement as HTMLElement) ?? document.body;
}

export const maxScroll = (scroller: HTMLElement) =>
  scroller.scrollHeight - scroller.clientHeight;

export function slotRect(grid: HTMLElement, el: HTMLElement): DOMRect {
  const { left, top } = grid.getBoundingClientRect();
  return new DOMRect(
    left + el.offsetLeft,
    top + el.offsetTop,
    el.offsetWidth,
    el.offsetHeight
  );
}

export function revealScroll(
  scroller: HTMLElement,
  area: DOMRect,
  slot: DOMRect,
  rest = 0
): number {
  const now = scroller.scrollTop;
  const top = slot.top - rest;
  if (
    top >= area.top + TOP_MARGIN &&
    top + slot.height <= area.bottom - BOTTOM_MARGIN
  ) {
    return now + rest;
  }
  const middle = area.top + (area.height - BAR_SPACE) / 2;
  const end = now + slot.top + slot.height / 2 - middle;
  return Math.max(0, Math.min(maxScroll(scroller), Math.round(end)));
}

export function scrollToWidget(
  grid: HTMLElement,
  layer: HTMLElement,
  id: string
): number {
  const el = widgetEl(grid, id);
  if (!el) return 0;
  const scroller = scrollParent(grid);
  const area = layer.getBoundingClientRect();
  const slot = slotRect(grid, el);
  const above = slot.top - area.top - TOP_MARGIN;
  const below = slot.bottom - area.bottom + BOTTOM_MARGIN;
  const now = scroller.scrollTop;
  const by = Math.min(above, Math.max(0, below));
  const end = Math.max(0, Math.min(maxScroll(scroller), now + by));
  scroller.scrollTo({
    top: end,
    behavior: prefersReducedMotion() ? "auto" : "smooth",
  });
  return end - now;
}

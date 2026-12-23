import { prefersReducedMotion } from "./drop-motion";

const TOP_MARGIN = 16;
const BOTTOM_MARGIN = 96;

export function scrollToWidget(
  grid: HTMLElement,
  layer: HTMLElement,
  id: string
): number {
  const el = grid.querySelector<HTMLElement>(`[data-wid="${CSS.escape(id)}"]`);
  const page = document.scrollingElement;
  if (!el || !page) return 0;
  const area = layer.getBoundingClientRect();
  const top = grid.getBoundingClientRect().top + el.offsetTop;
  const above = top - area.top - TOP_MARGIN;
  const below = top + el.offsetHeight - area.bottom + BOTTOM_MARGIN;
  const by = Math.min(above, Math.max(0, below));
  const end = Math.max(
    0,
    Math.min(page.scrollHeight - page.clientHeight, page.scrollTop + by)
  );
  const distance = end - page.scrollTop;
  page.scrollTo({
    top: end,
    behavior: prefersReducedMotion() ? "auto" : "smooth",
  });
  return distance;
}

import type { EnginePage, HoverRows } from "./engine-types";

export function attachHoverRows(page: EnginePage, rows: readonly HoverRows[]) {
  if (!rows.length) return;
  let lastX = -1;
  let lastY = -1;
  let keyboard: HoverRows | null = null;
  const clear = (row: HoverRows) => {
    if (row.get() >= 0) row.set(-1);
  };

  page.listen("pointermove", (event: PointerEvent) => {
    if (event.pointerType === "touch") return;
    if (event.clientX === lastX && event.clientY === lastY) return;
    lastX = event.clientX;
    lastY = event.clientY;
    keyboard = null;
    const target = event.target as Element;
    for (const row of rows) {
      const element = target.closest<HTMLElement>(row.selector);
      const index =
        element && !target.closest(row.ignore) ? row.hit(event, element) : -1;
      if (index !== row.get()) row.set(index);
      if (element && row.pointer) {
        element.style.cursor = index < 0 ? "" : "pointer";
      }
    }
  });

  page.element.addEventListener("pointerleave", (event) => {
    if (event.pointerType === "touch") return;
    lastX = -1;
    lastY = -1;
    rows.forEach(clear);
  });

  page.listen("pointerdown", (event: PointerEvent) => {
    const target = event.target as Element;
    for (const row of rows) if (!target.closest(row.selector)) clear(row);
  });

  page.listen("keydown", (event: KeyboardEvent) => {
    const target = event.target as Element;
    for (const row of rows) if (target.closest(row.selector)) keyboard = row;
  });

  page.listen("focusout", (event: FocusEvent) => {
    if (!keyboard) return;
    const { selector } = keyboard;
    if (!(event.target as Element).closest(selector)) return;
    if ((event.relatedTarget as Element | null)?.closest?.(selector)) return;
    clear(keyboard);
    keyboard = null;
  });
}

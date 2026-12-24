import { getFocusableElements } from "@renderer/hooks/use-focus-trap";

const isFocusLost = () =>
  document.activeElement === null || document.activeElement === document.body;

export const focusIfLost = (element: HTMLElement | null | undefined) => {
  if (!element || !isFocusLost()) return;
  element.focus({ preventScroll: true });
  if (element.matches(":focus-visible")) {
    element.scrollIntoView({ block: "nearest" });
  }
};

export const focusWithinIfLost = (container: HTMLElement | null) => {
  if (!container?.isConnected || !isFocusLost()) return;
  const [control] = getFocusableElements(container);
  if (control) {
    focusIfLost(control);
    return;
  }
  container.tabIndex = -1;
  focusIfLost(container);
};

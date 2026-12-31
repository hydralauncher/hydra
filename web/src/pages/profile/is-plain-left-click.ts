import type { MouseEvent } from "react";

/**
 * True for a click that a router link handles in this tab. Ctrl, Cmd,
 * Shift and middle clicks open a new tab or window, so the page must not
 * react to them (close a modal, switch a tab).
 */
export const isPlainLeftClick = (
  event: Pick<
    MouseEvent,
    "button" | "metaKey" | "ctrlKey" | "shiftKey" | "altKey"
  >
) =>
  event.button === 0 &&
  !event.metaKey &&
  !event.ctrlKey &&
  !event.shiftKey &&
  !event.altKey;

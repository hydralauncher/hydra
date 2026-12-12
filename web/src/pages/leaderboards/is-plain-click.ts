/**
 * A left click without modifier keys: the click a link handles in place.
 * Ctrl, Cmd, Shift or a middle click open the link elsewhere and should
 * leave the current page as it is.
 */
export const isPlainClick = (event: React.MouseEvent) =>
  event.button === 0 &&
  !event.metaKey &&
  !event.ctrlKey &&
  !event.shiftKey &&
  !event.altKey;

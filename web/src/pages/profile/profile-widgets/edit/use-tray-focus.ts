import {
  useEffect,
  useLayoutEffect,
  useRef,
  type FocusEvent as ReactFocusEvent,
} from "react";
import type { TrayVariant } from "../canvas/use-selection";

const focus = (el: HTMLElement | null | undefined) =>
  el?.focus({ preventScroll: true });

const isFocusLost = () => document.activeElement === document.body;

export function useTrayFocus(
  variant: TrayVariant | null,
  widgetId: string | null
) {
  const trayRef = useRef<HTMLDivElement>(null);
  const addRef = useRef<HTMLButtonElement>(null);
  const tileRef = useRef<HTMLElement | null>(null);
  const isInside = useRef(false);
  const isKeyboard = useRef(false);
  const shown = useRef({ variant, widgetId });

  useEffect(() => {
    const onKey = () => {
      isKeyboard.current = true;
    };
    const onPointer = () => {
      isKeyboard.current = false;
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("pointerdown", onPointer, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("pointerdown", onPointer, true);
    };
  }, []);

  useLayoutEffect(() => {
    const before = shown.current;
    shown.current = { variant, widgetId };
    if (before.variant === variant && before.widgetId === widgetId) return;
    const wouldLose = isInside.current || (isKeyboard.current && isFocusLost());

    if (!variant) {
      isInside.current = false;
      if (!wouldLose) return;
      const widget = before.widgetId
        ? document.querySelector<HTMLElement>(
            `[data-wid="${CSS.escape(before.widgetId)}"]`
          )
        : null;
      focus(widget ?? addRef.current);
      return;
    }

    if (variant === "library" && before.variant) {
      if (!wouldLose) return;
      const tile = tileRef.current;
      focus(tile?.isConnected ? tile : trayRef.current);
      return;
    }

    if (isKeyboard.current || wouldLose) focus(trayRef.current);
  }, [variant, widgetId]);

  const onFocus = (event: ReactFocusEvent<HTMLElement>) => {
    isInside.current = true;
    const tile = event.target.closest<HTMLElement>(".widget-tile");
    if (tile) tileRef.current = tile;
  };

  const onBlur = (event: ReactFocusEvent<HTMLElement>) => {
    isInside.current = event.currentTarget.contains(event.relatedTarget);
  };

  return { trayRef, addRef, onFocus, onBlur };
}

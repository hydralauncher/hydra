import {
  useEffect,
  useLayoutEffect,
  useRef,
  type FocusEvent as ReactFocusEvent,
} from "react";
import type { TrayVariant } from "../canvas/use-selection";

const focus = (el: HTMLElement | null | undefined) =>
  el?.focus({ preventScroll: true });

const rest = (el: HTMLElement | null | undefined) => {
  focus(el);
  el?.blur();
};

const MOVE_KEYS = new Set([
  "ArrowLeft",
  "ArrowRight",
  "ArrowUp",
  "ArrowDown",
  "Enter",
  " ",
]);

const TEXT_FIELD =
  'textarea, [contenteditable="true"], input:not([type="range"], [type="checkbox"], [type="radio"])';

const isKeyboardMove = ({ key, target }: KeyboardEvent) =>
  key === "Tab" ||
  (MOVE_KEYS.has(key) &&
    !(target instanceof Element && target.closest(TEXT_FIELD)));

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
    const onKey = (event: KeyboardEvent) => {
      if (isKeyboardMove(event)) isKeyboard.current = true;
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

    const giveBack = isKeyboard.current ? focus : rest;
    const widget = before.widgetId
      ? document.querySelector<HTMLElement>(
          `[data-wid="${CSS.escape(before.widgetId)}"]`
        )
      : null;
    const opener = document.querySelector<HTMLElement>(
      `[data-media="${before.variant}"]`
    );
    const isLeftOnWidget =
      !isKeyboard.current &&
      widget !== null &&
      (isFocusLost() || widget.contains(document.activeElement));

    if (!variant) {
      isInside.current = false;
      if (wouldLose || isLeftOnWidget)
        giveBack(widget ?? opener ?? addRef.current);
      return;
    }

    if (variant === "library" && before.variant) {
      if (wouldLose) {
        const tile = tileRef.current;
        giveBack(tile?.isConnected ? tile : trayRef.current);
      } else if (isLeftOnWidget) {
        rest(widget);
      }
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
